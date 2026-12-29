"""Verify wheel installation on Python 3.9–3.15; run this harness on Python 3.11+."""
import argparse
from email.parser import BytesParser
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import zipfile

from scripts.verification.verify_distribution import (
    ROOT, VERSION, artifact_names, detect_target, digest, verify_smoke,
)

PYTHONS = tuple(f"3.{minor}" for minor in range(9, 16))


class UnsupportedEnvironment(Exception):
    """uv has no managed interpreter for this Python/platform combination."""


def command(*args):
    # Ignore ambient uv indexes, target interpreters, find-links and user config.
    env = {key: value for key, value in os.environ.items()
           if not key.startswith("UV_") and key not in {"VIRTUAL_ENV", "PYTHONPATH", "PYTHONHOME"}}
    result = subprocess.run([str(arg) for arg in args], capture_output=True,
                            text=True, timeout=300, env=env)
    if result.returncode:
        raise RuntimeError(f"{' '.join(map(str, args))}\n{result.stdout}{result.stderr}")
    return result.stdout


def wheel_version(wheel):
    with zipfile.ZipFile(wheel) as package:
        metadata, = (name for name in package.namelist() if name.endswith(".dist-info/METADATA"))
        info = BytesParser().parsebytes(package.read(metadata))
    if info["Name"] != "pysculpt" or info["Version"] != VERSION:
        raise ValueError(f"Expected a local pysculpt {VERSION} release wheel")
    return info["Version"]


def verify_interpreter(python, requested, venv):
    probe = command(python, "-I", "-c", "import json, sys; print(json.dumps({"
                    "'version': list(sys.version_info[:2]), 'full': sys.version, "
                    "'prefix': sys.prefix, 'base': sys.base_prefix, 'executable': sys.executable}))")
    info = json.loads(probe)
    if info["version"] != list(map(int, requested.split("."))):
        raise ValueError(f"Interpreter substitution for {requested}: {info}")
    if Path(info["prefix"]).resolve() != venv.resolve() or info["prefix"] == info["base"]:
        raise ValueError(f"Interpreter is not in the isolated environment: {info}")
    print(f"Python {requested}: {info['full']} ({info['executable']})", flush=True)


def verify_install(requested, directory, source, version, published=False, *, checks=None):
    checks = {} if checks is None else checks
    checks["interpreter"] = "FAILED"
    venv = directory / f"Python {requested}"
    try:
        command("uv", "--no-config", "venv", "--managed-python", "--python", requested, venv)
    except RuntimeError as error:
        if re.search(r"No (?:download|interpreter) found|no managed Python.*available", str(error), re.I):
            raise UnsupportedEnvironment(str(error)) from error
        raise
    scripts = venv / ("Scripts" if os.name == "nt" else "bin")
    suffix = ".exe" if os.name == "nt" else ""
    python = scripts / f"python{suffix}"
    verify_interpreter(python, requested, venv)
    checks["interpreter"] = "PASS"
    checks["installation"] = "FAILED"
    options = ("--default-index", "https://pypi.org/simple") if published else ("--no-index",)
    command("uv", "--no-config", "pip", "install", "--python", python,
            "--no-deps", "--only-binary", ":all:", *options, source)
    checks["installation"] = "PASS"
    checks["installed_identity"] = "FAILED"
    installed = json.loads(command(
        python, "-I", "-c", "import importlib.metadata as m, json; d=m.distribution('pysculpt'); "
        "print(json.dumps({'name': d.metadata.get('Name'), 'version': d.version, 'path': str(d.locate_file(''))}))"))
    if (installed["name"] != "pysculpt" or installed["version"] != version
            or not Path(installed["path"]).resolve().is_relative_to(venv.resolve())):
        raise ValueError(f"Unexpected installed distribution: {installed}")
    binary = scripts / f"pysculpt{suffix}"
    if not binary.is_file() or not binary.resolve().is_relative_to(venv.resolve()):
        raise ValueError(f"Missing isolated executable: {binary}")
    checks["installed_identity"] = "PASS"
    checks["cli_smoke"] = "FAILED"
    verify_smoke(binary, version, compatibility=True)
    checks["cli_smoke"] = "PASS"


def verify_matrix(source, version, published=False, *, pythons=None):
    results = []
    for requested in PYTHONS if pythons is None else pythons:
        status, detail = "PASS", "installation, identity and CLI smoke scenarios"
        try:
            with tempfile.TemporaryDirectory(prefix="pysculpt-python-") as temp:
                verify_install(requested, Path(temp), source, version, published)
        except UnsupportedEnvironment as error:
            status, detail = "UNSUPPORTED", str(error)
        except Exception as error:
            status, detail = "FAIL", str(error) or type(error).__name__
        results.append({"python": requested, "status": status, "detail": detail})
        print(f"{status}: Python {requested}: {detail}", flush=True)
    print(json.dumps({"source": str(source), "version": version, "matrix": results}, indent=2))
    # An unavailable interpreter is reported separately but still blocks acceptance.
    return int(any(row["status"] != "PASS" for row in results))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--wheel", type=Path, help="exact local release wheel")
    source.add_argument("--pypi", metavar="VERSION", help="exact published version; never latest")
    parser.add_argument("--dist", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    if args.pypi:
        if not re.fullmatch(r"[0-9]+(?:\.[0-9]+)+(?:a[0-9]+|b[0-9]+|rc[0-9]+|\.post[0-9]+|\.dev[0-9]+)?", args.pypi):
            parser.error("--pypi requires an explicit version, e.g. 0.1.0")
        return verify_matrix(f"pysculpt=={args.pypi}", args.pypi, published=True)
    try:
        wheel = (args.wheel or args.dist / artifact_names(detect_target())[1]).resolve()
        if not wheel.is_file():
            print(f"FAIL: Missing release wheel: {wheel}\n"
                  "Build the native release wheel first:\n"
                  "  uvx --from maturin==1.10.2 maturin build --locked --release --out dist/python\n"
                  "Or select an existing wheel with --wheel PATH.", flush=True)
            return 1
        version = wheel_version(wheel)
        print(f"Wheel: {wheel}\nSHA256: {digest(wheel)}", flush=True)
        return verify_matrix(wheel, version)
    except ValueError as error:
        print(f"UNSUPPORTED: {error}" if str(error).startswith("Unsupported platform:")
              else f"FAIL: {error}", flush=True)
    except Exception as error:
        print(f"FAIL: {error}", flush=True)
    return 1


if __name__ == "__main__":
    sys.exit(main())
