"""Install and exercise a release wheel and archive on their native platform."""
import argparse
from email.parser import BytesParser
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile

from verify_worker_deadline import verify_deadline

ROOT = Path(__file__).resolve().parents[1]
PACKAGE = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]
VERSION = PACKAGE["version"]


def run(*command, **kwargs):
    return subprocess.run(command, check=True, timeout=180, **kwargs)


def verify_cli(binary):
    assert subprocess.check_output([binary, "--version"], text=True).strip() == f"pysculpt {VERSION}"
    assert "check" in subprocess.check_output([binary, "--help"], text=True)
    for suite in ("m4_regression", "m4_pyproject"):
        run(sys.executable, "-B", ROOT / "demo" / f"{suite}.py", binary)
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
        run(sys.executable, "-B", ROOT / "demo/m3_completion.py", binary)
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target")
    parser.add_argument("--dist", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    extension = "zip" if args.target.endswith("windows-msvc") else "tar.gz"
    archive = args.dist / "native" / f"pysculpt-{VERSION}-{args.target}.{extension}"
    wheel, = (args.dist / "python").glob(f"pysculpt-{VERSION}-*.whl")
    with tempfile.TemporaryDirectory(prefix="pysculpt-release-") as temp:
        binary = verify_archive(archive, Path(temp))
        verify_wheel_contents(wheel, binary)
        verify_wheel(wheel.resolve(), Path(temp))


if __name__ == "__main__":
    main()
