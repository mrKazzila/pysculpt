"""Install and exercise a release wheel and archive on their native platform."""
import argparse
from email.parser import BytesParser
import hashlib
import json
import os
import platform
import re
from pathlib import Path
import stat
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile

from scripts.verification.verify_worker_deadline import verify_deadline

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]
VERSION = PACKAGE["version"]


def run(*command, **kwargs):
    return subprocess.run(command, check=True, timeout=180, **kwargs)


def verify_smoke(binary, version=VERSION, *, compatibility=False):
    if subprocess.check_output([binary, "--version"], text=True, timeout=30).strip() != f"pysculpt {version}":
        raise ValueError(f"CLI version does not match pysculpt {version}")
    if "check" not in subprocess.check_output([binary, "--help"], text=True, timeout=30):
        raise ValueError("CLI help is missing the check subcommand")
    if compatibility:
        # Portable core scenarios have no platform/permission-based skips.
        run(sys.executable, "-B", ROOT / "tests/acceptance/cli_contract.py", binary,
            "CliContract.test_clean_and_empty", "CliContract.test_both_rules_and_filters",
            "CliContract.test_processing_errors_and_counts", "CliContract.test_argument_failures",
            "CliContract.test_unicode_bom_and_newlines")
        return
    for suite in ("cli_contract", "pyproject_init"):
        run(sys.executable, "-B", ROOT / "tests/acceptance" / f"{suite}.py", binary)


def verify_cli(binary):
    verify_smoke(binary)
    with tempfile.TemporaryDirectory(prefix="pysculpt-limits-") as directory:
        root = Path(directory)
        (root / "pysculpt.toml").write_text("")
        (root / "b valid.py").write_text("value = 1\n")
        with (root / "a oversized.py").open("wb") as file:
            file.truncate(8 * 1024 * 1024 + 1)
        result = subprocess.run(
            [binary, "check", ".", "--output-format", "json"], cwd=root,
            capture_output=True, text=True, timeout=30,
        )
        report = json.loads(result.stdout)
        assert result.returncode == 2 and report["summary"]["checked_files"] == 1, report
        assert report["summary"]["failed_files"] == 1, report
    if os.name == "posix":
        run(sys.executable, "-B", ROOT / "tests/acceptance/discovery_and_ordering.py", binary)
    if sys.platform in {"darwin", "linux"}:
        verify_deadline(binary)


def verify_archive(archive, directory):
    checksum, filename = Path(f"{archive}.sha256").read_text().split()
    assert filename == archive.name
    with archive.open("rb") as contents:
        assert hashlib.file_digest(contents, "sha256").hexdigest() == checksum
    windows = archive.suffix == ".zip"
    executable = "pysculpt.exe" if windows else "pysculpt"
    stem = archive.name.removesuffix(".zip").removesuffix(".tar.gz")
    entries = {f"{stem}/{name}" for name in (executable, "LICENSE", "INSTALLATION.md")}
    if windows:
        with zipfile.ZipFile(archive) as package:
            assert set(package.namelist()) == entries
            package.extractall(directory)
    else:
        with tarfile.open(archive) as package:
            assert set(package.getnames()) == entries
            assert all(member.isfile() for member in package.getmembers())
            package.extractall(directory, filter="data")
    binary = directory / stem / executable
    if not windows:
        assert binary.stat().st_mode & stat.S_IXUSR
    verify_cli(binary)
    return binary


def verify_wheel_contents(wheel, binary):
    with zipfile.ZipFile(wheel) as package:
        script, = (name for name in package.namelist() if name.endswith(f"/scripts/{binary.name}"))
        metadata, = (name for name in package.namelist() if name.endswith(".dist-info/METADATA"))
        info = BytesParser().parsebytes(package.read(metadata))
        assert info["Name"] == "pysculpt" and info["Version"] == VERSION
        assert info["License-Expression"] == "MIT" and not info.get_all("Requires-Dist")
        with package.open(script) as bundled, binary.open("rb") as extracted:
            assert hashlib.file_digest(bundled, "sha256").digest() == hashlib.file_digest(
                extracted, "sha256"
            ).digest(), "Wheel and native archive should contain the same executable"


def verify_wheel(wheel, directory):
    venv = directory / "venv with spaces"
    run(sys.executable, "-m", "venv", venv)
    scripts = venv / ("Scripts" if os.name == "nt" else "bin")
    suffix = ".exe" if os.name == "nt" else ""
    run(scripts / f"python{suffix}", "-m", "pip", "install", "--no-index",
        "--no-deps", wheel)
    verify_cli(scripts / f"pysculpt{suffix}")


PLATFORMS = {
    "aarch64-apple-darwin": "macosx_11_0_arm64",
    "x86_64-apple-darwin": "macosx_11_0_x86_64",
    "aarch64-unknown-linux-gnu": "manylinux_2_28_aarch64",
    "x86_64-unknown-linux-gnu": "manylinux_2_28_x86_64",
    "x86_64-pc-windows-msvc": "win_amd64",
}


def detect_target():
    system, machine = platform.system(), platform.machine().lower()
    arch = {"arm64": "aarch64", "aarch64": "aarch64",
            "amd64": "x86_64", "x86_64": "x86_64"}.get(machine)
    suffix = {"Darwin": "apple-darwin", "Linux": "unknown-linux-gnu",
              "Windows": "pc-windows-msvc"}.get(system)
    target = f"{arch}-{suffix}"
    if target not in PLATFORMS:
        raise ValueError(f"Unsupported platform: {system} {machine}")
    return target


def artifact_names(target):
    extension = "zip" if "windows" in target else "tar.gz"
    prefix = f"pysculpt-{VERSION}"
    return (f"native/{prefix}-{target}.{extension}",
            f"python/{prefix}-py3-none-{PLATFORMS[target]}.whl")


def digest(path):
    with path.open("rb") as contents:
        return hashlib.file_digest(contents, "sha256").hexdigest()


def verify_bundle(bundle):
    expected = {"SOURCE", "SHA256SUMS"}
    for target in PLATFORMS:
        archive, wheel = artifact_names(target)
        expected.update((archive, archive + ".sha256", wheel))
    paths = list(bundle.rglob("*"))
    if any(p.is_symlink() or not (p.is_file() or p.is_dir()) for p in paths):
        raise ValueError("Bundle contains a symlink or special file")
    actual = {p.relative_to(bundle).as_posix() for p in paths if p.is_file()}
    directories = {p.relative_to(bundle).as_posix() for p in paths if p.is_dir()}
    if actual != expected or directories != {"native", "python"}:
        raise ValueError(f"Missing files: {sorted(expected - actual)}; unexpected: "
                         f"{sorted(actual - expected | (directories - {'native', 'python'}))}")
    entries = {}
    for line in (bundle / "SHA256SUMS").read_text(encoding="ascii").splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  (.+)", line)
        if not match or match[2] in entries:
            raise ValueError(f"Malformed or duplicate SHA256SUMS entry: {line!r}")
        entries[match[2]] = match[1]
    if set(entries) != expected - {"SHA256SUMS"}:
        raise ValueError("SHA256SUMS inventory does not match expected release files")
    for name, checksum in entries.items():
        if digest(bundle / name) != checksum:
            raise ValueError(f"Checksum mismatch: {name}")
    for target in PLATFORMS:
        archive, _ = artifact_names(target)
        if (bundle / (archive + ".sha256")).read_text().split() != [
                entries[archive], Path(archive).name]:
            raise ValueError(f"Invalid archive checksum sidecar: {archive}")
    source = (bundle / "SOURCE").read_text().splitlines()
    if len(source) != 2 or not re.fullmatch(r"[0-9a-f]{40}", source[0]):
        raise ValueError("SOURCE must contain a full commit SHA and source reference")
    commit, ref = source
    if not ref.startswith(("refs/tags/", "refs/heads/")):
        raise ValueError(f"Invalid source reference: {ref}")
    run("git", "check-ref-format", ref, cwd=ROOT, capture_output=True)
    source_cargo = subprocess.check_output(
        ["git", "show", f"{commit}:Cargo.toml"], cwd=ROOT, text=True)
    if tomllib.loads(source_cargo)["package"]["version"] != VERSION:
        raise ValueError("Source version does not match release version")
    if ref.startswith("refs/tags/"):
        if ref != f"refs/tags/v{VERSION}":
            raise ValueError(f"Release tag does not match version {VERSION}: {ref}")
        tagged = subprocess.check_output(
            ["git", "rev-parse", "--verify", f"{ref}^{{commit}}"], cwd=ROOT, text=True).strip()
        if tagged != commit:
            raise ValueError(f"Source commit does not match local tag {ref}")
    print(f"Source: {commit} ({ref})", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", nargs="?")
    parser.add_argument("--dist", type=Path)
    args = parser.parse_args()
    stage = "platform detection"
    print(f"Release: {VERSION}", flush=True)
    try:
        detected = detect_target()
        print(f"Detected platform: {detected}", flush=True)
        target = args.target or detected
        if target != detected:
            raise ValueError(f"Explicit target {target} is incompatible with {detected}")
        print(f"PASS: {stage}", flush=True)
        dist = args.dist or ROOT / ("dist" if args.target else "bundle")
        stage = "bundle inventory, checksums and source"
        complete = (dist / "SOURCE").exists() or (dist / "SHA256SUMS").exists()
        if complete or not args.target:
            verify_bundle(dist)
            print(f"PASS: {stage}", flush=True)
        else:
            print("SKIP: bundle metadata (CI platform payload)", flush=True)
        stage = "artifact selection"
        archive_name, wheel_name = artifact_names(target)
        archive, wheel = dist / archive_name, dist / wheel_name
        for path in (archive, Path(f"{archive}.sha256"), wheel):
            if not path.is_file():
                raise ValueError(f"Missing artifact: {path}")
        print(f"Artifacts: {archive}\n           {wheel}\nPASS: {stage}", flush=True)
        with tempfile.TemporaryDirectory(prefix="pysculpt-release-") as temp:
            stage = "native archive and CLI regression/resource checks"
            binary = verify_archive(archive, Path(temp))
            print(f"PASS: {stage}", flush=True)
            stage = "wheel metadata and binary equivalence"
            verify_wheel_contents(wheel, binary)
            print(f"PASS: {stage}", flush=True)
            stage = "isolated wheel installation and CLI regression/resource checks"
            verify_wheel(wheel.resolve(), Path(temp))
            print(f"PASS: {stage}", flush=True)
    except Exception as error:
        print(f"FAIL: {stage}: {error or type(error).__name__}\nVerification: FAILED", flush=True)
        return 1
    print("Verification: PASSED", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
