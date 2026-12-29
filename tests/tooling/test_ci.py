"""Regression tests for the CI gate, comparison, and publisher."""

import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import patch
import zipfile

from scripts.ci import compare, msrv, publish_comparison as publisher


ROOT = Path(__file__).resolve().parents[2]
BASE = "a" * 40
HEAD = "b" * 40


def output(violations=(), errors=()):
    return json.dumps({
        "schema_version": 1,
        "summary": {
            "discovered_files": 2, "failed_files": len(errors),
            "checked_files": 2 - len(errors),
            "violation_count": len(violations), "error_count": len(errors),
        },
        "violations": list(violations), "errors": list(errors),
    })


def finding(path, rule="PSC001"):
    declaration = {"name": "Member", "category": "public-methods",
                   "range": {"start": 10, "end": 15}, "line": 2, "column": 5}
    return {"rule_id": rule, "rule_name": "class-member-order", "path": str(path),
            "scope": "Example", "message": "A diagnostic", "element": declaration,
            "preceding": dict(declaration, name="Other")}


class QualityTests(unittest.TestCase):
    def test_ruff_dependencies_share_an_exact_pin(self):
        manifest = tomllib.loads((ROOT / "Cargo.toml").read_text())
        crates = ("ruff_python_parser", "ruff_python_ast", "ruff_source_file", "ruff_text_size")
        versions = {manifest["dependencies"][name] for name in crates}
        self.assertEqual(len(versions), 1)
        self.assertRegex(versions.pop(), r"^=\d+\.\d+\.\d+$")

    def test_msrv_manifest_formats(self):
        for version, expected in (("1.98", "1.98.0"), ("1.98.2", "1.98.2"),
                                  ("1", None), ("1.98.beta", None), ("1.98.0.1", None),
                                  ("01.98", None), (None, None)):
            with self.subTest(version=version), tempfile.TemporaryDirectory() as directory:
                manifest = Path(directory) / "Cargo.toml"
                manifest.write_text("[package]\n" + (
                    f'rust-version = "{version}"\n' if version is not None else ""))
                if expected is None:
                    with self.assertRaises(ValueError):
                        msrv.rust_version(manifest)
                else:
                    self.assertEqual(msrv.rust_version(manifest), expected)

    @unittest.skipUnless(shutil.which("bash") and shutil.which("jq"), "requires Bash and jq")
    def test_check_all_rejects_unsuccessful_dependencies(self):
        ci = (ROOT / ".github/workflows/ci.yml").read_text().split("  check_all:\n")[1]
        self.assertIn("if: always()", ci)
        jobs = ci.split("needs: [", 1)[1].split("]", 1)[0].split(", ")
        command = ci.split("run: ", 1)[1].strip()
        for result in ("success", "failure", "cancelled", "skipped", "abandoned", ""):
            for job in jobs:
                results = {name: {"result": result if name == job else "success"} for name in jobs}
                with self.subTest(job=job, result=result):
                    proc = subprocess.run(["bash", "-c", command],
                                          env={"PATH": os.environ["PATH"],
                                               "RESULTS": json.dumps(results)},
                                          capture_output=True, check=False)
                    self.assertEqual(proc.returncode == 0, result == "success")
        for results in ({}, {name: {} for name in jobs}):
            proc = subprocess.run(["bash", "-c", command],
                                  env={"PATH": os.environ["PATH"], "RESULTS": json.dumps(results)},
                                  capture_output=True, check=False)
            self.assertNotEqual(proc.returncode, 0)

    def test_mandatory_gate_excludes_optional_workflows(self):
        ci = (ROOT / ".github/workflows/ci.yml").read_text()
        gate = ci.split("  check_all:\n", 1)[1]
        self.assertIn("needs: [lint, test, msrv, tooling, workflow_security, dependencies]", gate)
        self.assertNotIn("macos", ci.lower())
        self.assertNotIn("compare", gate)
        self.assertRegex(ci, r"\{os: ubuntu-24\.04, platform: Linux[,}]")
        self.assertRegex(ci, r"\{os: windows-2025, platform: Windows[,}]")
        self.assertNotIn("continue-on-error", ci)

    def test_macos_is_reusable_and_release_requires_both_gates(self):
        macos = (ROOT / ".github/workflows/ci-macos.yml").read_text()
        ci = (ROOT / ".github/workflows/ci.yml").read_text()
        release = (ROOT / ".github/workflows/release-artifacts.yml").read_text()
        self.assertTrue(macos.startswith("name: CI / macOS\n"))
        for trigger in ("pull_request:\n    branches: [main]", "push:\n    branches: [main]",
                        "workflow_dispatch:", "workflow_call:"):
            self.assertIn(trigger, macos)
        self.assertIn("runs-on: macos-15\n", macos)
        self.assertIn("contents: read", macos)
        self.assertIn("persist-credentials: false", macos)
        for workflow in (macos, ci):
            self.assertIn("run: bash scripts/ci/test_platform.sh", workflow)
            self.assertNotIn("continue-on-error", workflow)
        self.assertIn("default: reusable", macos)
        self.assertIn("group: ci-macos-", macos)
        cancellation = macos.split("  cancel-in-progress: ", 1)[1].splitlines()[0]
        self.assertEqual(cancellation, "${{ inputs.invocation == '' && github.event_name == 'pull_request' }}")
        main_call = release.split("  quality:\n", 1)[1].split("  quality_macos:", 1)[0]
        self.assertIn("uses: ./.github/workflows/ci.yml", main_call)
        self.assertNotIn("if:", main_call)
        macos_call = release.split("  quality_macos:\n", 1)[1].split("  target:", 1)[0]
        self.assertIn("uses: ./.github/workflows/ci-macos.yml", macos_call)
        self.assertNotIn("if:", macos_call)
        self.assertNotIn("continue-on-error", release)
        target = release.split("  target:\n", 1)[1].split("  assembly:", 1)[0]
        self.assertIn("needs: [quality, quality_macos]", target)
        # Default job success() must govern the build, without an always() override.
        target_job = target.split("    steps:", 1)[0]
        self.assertNotIn("if:", target_job)
        for platform in ("aarch64-apple-darwin", "x86_64-apple-darwin"):
            self.assertIn(platform, target_job)

    @unittest.skipUnless(sys.platform != "win32" and shutil.which("bash"),
                         "requires POSIX executable stubs and Bash")
    def test_shared_platform_coverage_and_failures(self):
        portable = ["cli_contract.py", "pyproject_init.py"]
        posix = ["release_edges.py", "declaration_order.py", "configuration.py",
                 "configuration_matrix.py", "discovery_and_ordering.py"]
        with tempfile.TemporaryDirectory() as directory:
            scratch = Path(directory)
            # Stub executables exercise shell branching and failure propagation offline.
            stub = (f"#!{sys.executable}\nimport os, sys\n"
                    "from pathlib import Path\n"
                    "name = Path(sys.argv[0]).name\n"
                    "line = name + ' ' + ' '.join(sys.argv[1:])\n"
                    "with open(os.environ['COMMAND_LOG'], 'a') as log: log.write(line + '\\n')\n"
                    "sys.exit(23 if os.environ.get('FAIL_COMMAND') == line else 0)\n")
            for executable in ("cargo", "python"):
                path = scratch / executable
                path.write_text(stub)
                path.chmod(0o755)
            for platform in ("Linux", "Windows", "macOS"):
                binary = "target/release/pysculpt" + (".exe" if platform == "Windows" else "")
                commands = ["cargo test --locked --all-features", "cargo build --locked --release"]
                commands += [f"python -B tests/acceptance/{name} {binary} -v" for name in portable]
                if platform != "Windows":
                    commands += ["python -B tests/acceptance/release_edges.py -v"]
                    commands += [f"python -B tests/acceptance/{name} {binary}" for name in posix[1:]]
                for failed in (None, *commands):
                    with self.subTest(platform=platform, failed=failed):
                        log = scratch / "commands"
                        log.write_text("")
                        env = dict(os.environ, PATH=str(scratch) + os.pathsep + os.environ["PATH"],
                                   RUNNER_OS=platform, COMMAND_LOG=str(log), FAIL_COMMAND=failed or "")
                        proc = subprocess.run(["bash", str(ROOT / "scripts/ci/test_platform.sh")],
                                              env=env, capture_output=True, check=False)
                        self.assertEqual(proc.returncode, 23 if failed else 0, proc.stderr)
                        expected = commands[:commands.index(failed) + 1] if failed else commands
                        self.assertEqual(log.read_text().splitlines(), expected)


class ComparisonTests(unittest.TestCase):
    def test_normalizes_and_compares_diagnostics(self):
        root = Path("/corpus")
        base = compare.parse_report(output([finding(root / "same.py"), finding("old.py"),
                                            finding("changed.py")]), 1, root)[1]
        head = compare.parse_report(output([finding("same.py"), finding("new.py"),
                                            finding("changed.py", "PSC002")]), 1, root)[1]
        self.assertEqual(compare.differences(base, base),
                         {"added": [], "removed": [], "changed_rules": [], "unchanged": 3})
        diff = compare.differences(base, head)
        self.assertEqual([item[0] for item in diff["added"]], ["new.py"])
        self.assertEqual([item[0] for item in diff["removed"]], ["old.py"])
        self.assertEqual(diff["changed_rules"][0]["after"][-1], "PSC002")
        self.assertEqual(diff["unchanged"], 1)

    def test_parsing_failures_are_distinct_from_malformed_output(self):
        error = {"kind": "parse", "path": "/corpus/bad.py", "message": "Invalid source",
                 "range": {"start": 0, "end": 0}, "line": 1, "column": 1}
        counts, _, errors = compare.parse_report(output(errors=[error]), 2, Path("/corpus"))
        self.assertEqual((counts["checked_files"], errors[0]["path"]), (1, "bad.py"))
        invalid = [("not JSON", 0), (output().replace('"schema_version": 1',
                                                   '"schema_version": 2'), 0),
                   (output([finding("x.py")]), 0)]
        for report, code in invalid:
            with self.assertRaises(ValueError):
                compare.parse_report(report, code, Path("/corpus"))

    @unittest.skipUnless(sys.platform != "win32", "requires POSIX process groups")
    def test_timeout_and_unexpected_exit(self):
        with tempfile.TemporaryDirectory() as directory:
            command = [sys.executable, "-c", "import time; time.sleep(20)"]
            status, code, _, _, _ = compare.execute(command, directory, None, timeout=0.1)
            self.assertEqual((status, code), ("timeout", None))
            command = [sys.executable, "-c", "raise SystemExit(42)"]
            status, code, _, _, _ = compare.execute(command, directory, None)
            self.assertEqual((status, code), ("unexpected_exit", 42))
            command = [sys.executable, "-c", "import os, signal; os.kill(os.getpid(), signal.SIGKILL)"]
            self.assertEqual(compare.execute(command, directory, None)[0], "crash")

    def test_completed_processing_errors_are_measured_and_flagged(self):
        def run_sample(binary, root, cache, config, scratch, env):
            result = {"status": "processing_error", "seconds": 2, "rss_kib": 1234}
            output = (dict.fromkeys(compare.COUNTERS, 0), compare.Counter(), ["matching error"])
            return result, output

        with tempfile.TemporaryDirectory() as directory, patch.object(compare, "sample", run_sample):
            root = Path(directory)
            report = compare.measure({"name": "Fixture", "revision": HEAD}, root,
                                     {"base": Path("base"), "head": Path("head")},
                                     root / "config", root, {}, None)
        summary = compare.publication(report)
        self.assertEqual(summary["statuses"], ["unchanged_errors"])
        self.assertEqual(summary["delta_percent"]["warm_seconds"], 0)
        report["runs"]["head"]["processing_errors"] = ["different error"]
        self.assertIsNone(compare.publication(report)["delta_percent"]["warm_seconds"])

    def test_missing_measurements_render_consistently_and_remain_null(self):
        project = {"name": "Fixture", "revision": HEAD}
        metadata = {"base_sha": BASE, "head_sha": HEAD}
        for available in (None, 0, 12.5):
            metrics = dict.fromkeys(publisher.PERCENT_KEYS)
            metrics["cold_seconds"] = available
            summary = dict(project, diagnostics=None, checked_files_delta=None,
                           delta_percent=metrics, statuses=[])
            encoded = json.dumps(dict(metadata, projects=[summary]))
            report = dict(json.loads(encoded), schema_version=1, pr=43, run_id=13, attempt=2)
            artifact = compare.markdown([project], [summary], metadata)
            comment = publisher.render(report, 13, "owner/repo")
            for rendered in (artifact, comment):
                self.assertIn("Unavailable", rendered)
                self.assertNotIn("—", rendered)
                if available is not None:
                    self.assertIn(f"{available:+.2f}%", rendered)
                else:
                    self.assertNotIn("+0.00%", rendered)
            self.assertIsNone(report["projects"][0]["delta_percent"]["warm_seconds"])
            self.assertEqual(report["projects"][0]["delta_percent"]["cold_seconds"], available)

    def test_incomplete_measurement_is_unavailable(self):
        self.assertIsNone(compare.median([1, 2]))
        self.assertIsNone(compare.median([1, 2, None]))
        self.assertEqual(compare.median([10, 4, 5]), 5)
        self.assertIsNone(compare.percent(None, 2))

    def test_measures_cold_then_warm_and_keeps_caches_separate(self):
        seen = set()

        def run_sample(binary, root, cache, config, scratch, env):
            marker = cache / "populated"
            if not marker.exists():
                self.assertNotIn(cache, seen)
                seen.add(cache)
                marker.touch()
                elapsed = 2
            else:
                elapsed = 1
            return {"status": "ok", "seconds": elapsed, "rss_kib": None}, compare.parse_report(
                output(), 0, root)

        with tempfile.TemporaryDirectory() as directory, patch.object(compare, "sample", run_sample):
            root = Path(directory)
            report = compare.measure({}, root, {"base": Path("base"), "head": Path("head")},
                                     root / "config", root, {}, None)
        self.assertEqual(len(seen), 2 * compare.ITERATIONS)
        self.assertEqual(report["runs"]["base"]["samples"]["cold_seconds"], 2)
        self.assertEqual(report["runs"]["base"]["samples"]["warm_seconds"], 1)
        self.assertIsNone(report["runs"]["head"]["samples"]["warm_rss_kib"])
        self.assertEqual(report["file_count_delta"]["checked_files"], 0)


class PublisherTests(unittest.TestCase):
    def setUp(self):
        self.run = {"id": 13, "run_attempt": 2, "workflow_id": 41, "repository": {"id": 99},
                    "path": ".github/workflows/ci-compare.yml", "event": "pull_request",
                    "status": "completed", "conclusion": "success", "head_sha": HEAD,
                    "head_branch": "patch", "head_repository": {"id": 10}, "pull_requests": []}
        self.pull = {"number": 43, "state": "open",
                     "head": {"ref": "patch", "sha": HEAD, "repo": {"id": 10}},
                     "base": {"ref": "main", "sha": BASE, "repo": {"id": 99}}}
        self.report = {"schema_version": 1, "base_sha": BASE, "head_sha": HEAD,
                       "pr": 43, "run_id": 13, "attempt": 2}

    def test_fork_run_and_stale_or_mismatched_metadata(self):
        publisher.validate_identity(self.run, 99, 41, self.run)
        publisher.validate_pull(self.report, self.run, self.pull, 99)
        for key, value in (("run_id", 9), ("attempt", 1), ("pr", 51), ("base_sha", HEAD),
                           ("head_sha", BASE)):
            with self.subTest(key=key), self.assertRaises(ValueError):
                publisher.validate_pull(dict(self.report, **{key: value}), self.run, self.pull, 99)
        for key, value in (("id", 1), ("workflow_id", 42), ("event", "workflow_dispatch"),
                           ("path", ".github/workflows/other.yml"), ("conclusion", "failure")):
            with self.subTest(key=key), self.assertRaises(ValueError):
                publisher.validate_identity(dict(self.run, **{key: value}), 99, 41, self.run)
        with self.assertRaises(ValueError):
            publisher.validate_pull(self.report, dict(self.run, head_repository={"id": 11}),
                                    self.pull, 99)

    def test_archive_allows_only_bounded_publication_data(self):
        def archive(name, content):
            stream = io.BytesIO()
            with zipfile.ZipFile(stream, "w", compression=zipfile.ZIP_DEFLATED) as entries:
                entries.writestr(name, content)
            return stream.getvalue()

        self.assertEqual(publisher.read_artifact(archive("publication.json", "{}")), {})
        for name, raw in (("../publication.json", "{}"),
                          ("publication.json", " " * (1 + publisher.REPORT_LIMIT))):
            with self.assertRaises(ValueError):
                publisher.read_artifact(archive(name, raw))

    def test_rejects_comment_injection_and_invalid_measurements(self):
        project = {"name": "A project", "revision": HEAD, "statuses": [],
                   "diagnostics": [0, 0, 0, 3], "checked_files_delta": 0,
                   "delta_percent": dict.fromkeys(publisher.PERCENT_KEYS)}
        report = dict(self.report, projects=[project])
        self.assertIn("A project", publisher.render(report, 13, "owner/repo"))
        for key, value in (("name", "@someone"), ("statuses", ["<script>"]),
                           ("delta_percent", dict.fromkeys(publisher.PERCENT_KEYS, float("nan")))):
            with self.subTest(key=key), self.assertRaises(ValueError):
                publisher.render(dict(report, projects=[dict(project, **{key: value})]),
                                 13, "owner/repo")

    def test_creates_then_updates_one_comment(self):
        project = {"name": "A project", "revision": HEAD, "statuses": [],
                   "diagnostics": [0, 0, 0, 3], "checked_files_delta": 0,
                   "delta_percent": dict.fromkeys(publisher.PERCENT_KEYS)}
        report = dict(self.report, projects=[project])
        stream = io.BytesIO()
        with zipfile.ZipFile(stream, "w") as archive:
            archive.writestr("publication.json", json.dumps(report))
        content = stream.getvalue()
        artifact = {"name": "comparison-publication-13-2", "id": 24, "expired": False,
                    "size_in_bytes": len(content),
                    "digest": f"sha256:{hashlib.sha256(content).hexdigest()}"}
        run = dict(self.run, run_number=13)
        root = "repos/owner/repo"
        comments = []
        writes = []
        responses = {
            f"{root}/actions/runs/13": run,
            f"{root}/actions/workflows/ci-compare.yml": {"id": 41},
            f"{root}/actions/runs/13/artifacts?name=comparison-publication-13-2&per_page=100":
                {"total_count": 1, "artifacts": [artifact]},
            f"{root}/pulls/43": self.pull,
            f"{root}/issues/43/comments": [comments],
        }

        def request(endpoint, *options, data=None):
            if endpoint == f"{root}/actions/artifacts/24/zip":
                return content
            if data is not None:
                writes.append((endpoint, options))
                comments[:] = [{"id": 123, "user": {"login": "github-actions[bot]"},
                                "body": data["body"]}]
                return b"{}"
            return json.dumps(responses[endpoint]).encode()

        event = {"action": "completed", "workflow_run": run,
                 "repository": {"id": 99, "full_name": "owner/repo"}}
        with patch.object(publisher, "gh", request):
            publisher.publish(event, "owner/repo")
            publisher.publish(event, "owner/repo")
            artifact["digest"] = "sha256:" + "0" * 64
            with self.assertRaises(ValueError):
                publisher.publish(event, "owner/repo")
        self.assertEqual(writes, [
            (f"{root}/issues/43/comments", ("-X", "POST", "--input", "-")),
            (f"{root}/issues/comments/123", ("-X", "PATCH", "--input", "-")),
        ])
