"""Verify an approved release on TestPyPI or PyPI without publishing access."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import signal
import tempfile
import time

from scripts.release.testpypi import approved, approved_artifact_id
from scripts.verification.registry import PYPI, TEST_PYPI, RegistryError, wait_for_inventory
from scripts.verification.verify_distribution import VERSION, artifact_names, detect_target, digest
from scripts.verification.verify_python import PYTHONS, UnsupportedEnvironment, verify_install

LINUX_TARGET = "x86_64-unknown-linux-gnu"


class DeadlineExceeded(RuntimeError):
    """The verifier exhausted its overall execution budget."""


@contextmanager
def deadline(seconds):
    # An idle socket timeout alone does not bound a slow but active response.
    def expired(_signum, _frame):
        raise DeadlineExceeded("Overall verification deadline exceeded")

    previous = signal.signal(signal.SIGALRM, expired)
    signal.setitimer(signal.ITIMER_REAL, seconds)
    try:
        yield
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, previous)


def install_matrix(wheel, version, directory, pythons, rows):
    for requested in pythons:
        checks = {}
        row = {"python": requested, "status": "FAILED", "checks": checks}
        rows.append(row)
        try:
            verify_install(requested, directory, wheel, version, checks=checks)
        except DeadlineExceeded:
            raise
        except UnsupportedEnvironment:
            row.update(status="UNSUPPORTED", reason="No managed interpreter for this platform")
        except Exception as error:
            failed = next((name for name, status in checks.items() if status == "FAILED"), "setup")
            row["reason"] = f"{failed} failed ({type(error).__name__})"
        else:
            row["status"] = "PASS"
    if any(row["status"] != "PASS" for row in rows):
        versions = ", ".join(row["python"] for row in rows if row["status"] != "PASS")
        raise RegistryError(f"Python installation or CLI checks failed on {versions}; inspect matrix results")


def numeric_env(name):
    value = os.environ.get(name, "")
    return value if re.fullmatch(r"[1-9][0-9]*", value) else None


def verify(registry, bundle, report, *, seconds, pythons):
    started = time.monotonic()
    report.update(registry=registry.label, version=VERSION, source=None,
                  build_run=numeric_env("RUN_ID"), publisher_run=numeric_env("GITHUB_RUN_ID"),
                  artifact_id=None, expected_files={}, json_files=[],
                  simple_files=[], byte_checksums={}, advertised_checksums=False, attempts=[],
                  expected_python=list(pythons), python=[], status="failed", failure_reason=None)
    try:
        with deadline(seconds):
            try:
                report["artifact_id"] = approved_artifact_id()
            except ValueError as error:
                raise RegistryError(str(error)) from None
            try:
                manifest = approved(bundle)
            except (OSError, ValueError, KeyError, TypeError):
                raise RegistryError("Approved artifact unavailable or invalid; inspect its identity and retention") from None
            report.update(source=manifest["source"], expected_files=manifest["files"])
            if os.environ.get("UV_SETUP", "success") != "success":
                raise RegistryError("Registry verification tooling setup failed; inspect the installation step and retry verification")
            if detect_target() != LINUX_TARGET:
                raise RegistryError("Registry installation verification requires Linux x86_64")
            with tempfile.TemporaryDirectory(prefix="pysculpt-registry-") as temp:
                root = Path(temp)
                wait_for_inventory(registry, manifest, root, report)
                wheel = root / Path(artifact_names(LINUX_TARGET)[1]).name
                if digest(wheel) != manifest["files"][wheel.name]:
                    raise RegistryError("Integrity failure: Installation wheel SHA256 differs from approved bytes")
                install_matrix(wheel, manifest["version"], root, pythons, report["python"])
    except (RegistryError, DeadlineExceeded) as error:
        report["failure_reason"] = str(error)
        if report["attempts"] and report["attempts"][-1]["status"] == "checking":
            report["attempts"][-1]["status"] = str(error)
    except Exception as error:
        report["failure_reason"] = f"Verification infrastructure failed ({type(error).__name__}); inspect runner setup"
    else:
        report["status"] = "passed"
    finally:
        report["duration_seconds"] = round(time.monotonic() - started, 2)


def summary(report):
    registry = report["registry"]
    production = registry == PYPI.label
    passed = report["status"] == "passed"
    result = "passed" if passed else "failed"
    outcome = f"Published, verification {result}." if production else f"Staging verification {result}."
    source = report["source"]
    lines = [f"### {registry} · pysculpt {report['version']}", "", f"**{outcome}**", "",
             f"Build run {report['build_run'] or 'unavailable'} · "
             f"Approved artifact {report['artifact_id'] or 'unavailable'} · "
             f"Source {source[0] if source else 'unavailable'}",
             f"Verification took {report['duration_seconds']} seconds "
             f"over {len(report['attempts'])} registry attempts."]
    if report["failure_reason"]:
        lines += ["", report["failure_reason"]]
        if production:
            lines += ["Confirm the publication job succeeded and rerun the failed verification job."]
    lines += ["", "| File | JSON API | Simple API | Downloaded SHA256 |",
              "| --- | --- | --- | --- |"]
    for name in sorted(set(report["expected_files"]) | set(report["json_files"]) | set(report["simple_files"])):
        lines.append(f"| `{name}` | {report['json_files'].count(name)} | {report['simple_files'].count(name)} "
                     f"| {'matched' if name in report['byte_checksums'] else 'unverified'} |")
    lines += ["", f"Advertised hashes matched in both APIs: {report['advertised_checksums']}."]
    if report["attempts"]:
        lines += ["", "Registry attempts"]
        lines += [f"- {row['number']}. {row['status']}" for row in report["attempts"]]
    if report["python"]:
        lines += ["", "Python installation and CLI checks"]
        lines += [f"- {row['python']} · {row['status']} · "
                  f"{row.get('reason', 'installed identity, version, help and portable CLI contract')}"
                  for row in report["python"]]
    attempted = {row["python"] for row in report["python"]}
    unchecked = [version for version in report["expected_python"] if version not in attempted]
    if unchecked:
        lines += ["", f"Python checks not started for {', '.join(unchecked)}."]
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("registry", choices=("testpypi", "pypi"))
    parser.add_argument("--bundle", type=Path, default=Path("bundle"))
    parser.add_argument("--report", type=Path, default=Path("registry-verification.json"))
    args = parser.parse_args()
    production = args.registry == "pypi"
    report = {}
    verify(PYPI if production else TEST_PYPI, args.bundle, report,
           seconds=(24 if production else 14) * 60, pythons=PYTHONS if production else ("3.12",))
    args.report.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    output = summary(report)
    print(output, end="")
    if location := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(location, "a") as file:
            file.write(output)
    return int(report["status"] != "passed")


if __name__ == "__main__":
    raise SystemExit(main())
