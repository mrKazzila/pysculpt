"""Approve, reconcile and smoke-test the exact TestPyPI release inventory."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
from urllib.error import HTTPError, URLError
from urllib.parse import urlsplit
from urllib.request import urlopen

from scripts.verification.verify_distribution import (
    PLATFORMS, VERSION, artifact_names, digest, verify_smoke,
)

INDEX = "https://test.pypi.org/simple/"


def enabled(value):
    if value not in ("", "false", "true"):
        raise ValueError("TEST_PYPI_ENABLED must be unset, false, or true (case sensitive)")
    return value == "true"


def approve(bundle):
    # Called only after verify_release_build.sh has checked the original bundle.
    source = (bundle / "SOURCE").read_text().splitlines()
    checksums = dict(line.split("  ", 1)[::-1]
                     for line in (bundle / "SHA256SUMS").read_text().splitlines())
    files = {Path(name).name: checksum for name, checksum in checksums.items()
             if name.startswith("python/")}
    manifest = {"version": VERSION, "source": source, "files": files}
    (bundle / "approval.json").write_text(json.dumps(manifest, sort_keys=True) + "\n")
    return approved(bundle)


def approved(bundle):
    manifest = json.loads((bundle / "approval.json").read_text())
    if manifest["version"] != VERSION or manifest["source"] != [
            os.environ["GITHUB_SHA"], os.environ["GITHUB_REF"]]:
        raise ValueError("Approved distribution source/version mismatch")
    expected = {Path(artifact_names(target)[1]).name for target in PLATFORMS}
    paths = list((bundle / "python").iterdir())
    if (set(manifest["files"]) != expected or {p.name for p in paths} != expected
            or any(p.is_symlink() or not p.is_file() for p in paths)):
        raise ValueError("Unexpected approved distribution contents")
    for path in paths:
        if digest(path) != manifest["files"][path.name]:
            raise ValueError(f"Approved checksum mismatch: {path.name}")
    return manifest


def fetch(version):
    try:
        with urlopen(f"https://test.pypi.org/pypi/pysculpt/{version}/json", timeout=30) as response:
            return json.load(response)
    except HTTPError as error:
        error.close()
        if error.code == 404:
            return None
        raise


def missing(manifest, metadata):
    if metadata is None:
        return sorted(manifest["files"])
    if metadata["info"]["version"] != manifest["version"] or metadata["info"]["name"] != "pysculpt":
        raise ValueError("Registry package/version mismatch")
    seen = set()
    for file in metadata["urls"]:
        name = file["filename"]
        if (name in seen or name not in manifest["files"] or file.get("yanked")
                or file["digests"]["sha256"] != manifest["files"][name]
                or file["packagetype"] != ("bdist_wheel" if name.endswith(".whl") else "sdist")):
            raise ValueError(f"Conflicting or unexpected TestPyPI file: {name}")
        seen.add(name)
    return sorted(set(manifest["files"]) - seen)


def prepare(bundle, destination):
    manifest = approved(bundle)
    # Fail on API errors; only a genuine 404 proves that the version is absent.
    names = missing(manifest, fetch(manifest["version"]))
    destination.mkdir()  # Never reuse stale upload contents.
    for name in names:
        shutil.copyfile(bundle / "python" / name, destination / name)
        if digest(destination / name) != manifest["files"][name]:
            raise ValueError(f"Upload copy mismatch: {name}")
    return bool(names)


def verify_available(manifest, metadata):
    for file in metadata["urls"]:
        url = urlsplit(file["url"])
        if (url.scheme != "https" or url.hostname != "test-files.pythonhosted.org"
                or url.username or url.password or url.port not in (None, 443)):
            raise ValueError("Unexpected TestPyPI distribution host")
        # Verify every remote file, not just registry-advertised hashes. Streaming
        # avoids retaining all cross-platform wheels in the smoke-test workspace.
        checksum = hashlib.sha256()
        size = 0
        with urlopen(file["url"], timeout=30) as response:
            final = urlsplit(response.url)
            if final.scheme != "https" or final.hostname != "test-files.pythonhosted.org":
                raise ValueError("Unexpected TestPyPI distribution redirect")
            while block := response.read(1024 * 1024):
                size += len(block)
                if size > 100 * 1024 * 1024:
                    raise ValueError("TestPyPI distribution exceeds 100 MiB")
                checksum.update(block)
        if checksum.hexdigest() != manifest["files"][file["filename"]]:
            raise ValueError(f"Published file bytes conflict: {file['filename']}")


def wait_for_inventory(manifest, attempts=12, pause=time.sleep):
    for attempt in range(attempts):
        try:
            metadata = fetch(manifest["version"])
            absent = missing(manifest, metadata)
            if not absent:
                verify_available(manifest, metadata)
                return
        except (URLError, TimeoutError) as error:
            # Only transient transport/server errors get bounded propagation retries.
            if isinstance(error, HTTPError):
                error.close()
            if isinstance(error, HTTPError) and error.code not in (404, 429, 500, 502, 503, 504):
                raise
        if attempt + 1 < attempts:
            pause(15)
    raise ValueError("TestPyPI inventory did not converge within the propagation window")


def command(*args):
    env = {key: value for key, value in os.environ.items()
           if not key.startswith(("PIP_", "PYTHON")) and key != "VIRTUAL_ENV"}
    env["PIP_CONFIG_FILE"] = os.devnull
    return subprocess.check_output([str(arg) for arg in args], text=True, timeout=300, env=env)


def smoke(manifest, attempts=6, pause=time.sleep):
    with tempfile.TemporaryDirectory(prefix="pysculpt-testpypi-") as temp:
        root = Path(temp)
        command(sys.executable, "-I", "-m", "venv", root / "venv")
        python = root / "venv/bin/python"
        downloads = root / "downloads"
        downloads.mkdir()
        # Verify the bytes selected by the Simple API before executing them.
        for attempt in range(attempts):
            try:
                command(python, "-I", "-m", "pip", "download", "--index-url", INDEX,
                        "--no-deps", "--only-binary=:all:", "--no-cache-dir",
                        "--disable-pip-version-check", "--dest", downloads,
                        f"pysculpt=={manifest['version']}")
                break
            except subprocess.CalledProcessError:
                if attempt + 1 == attempts:
                    raise
                pause(15)
        wheel, = downloads.iterdir()
        if wheel.name not in manifest["files"] or digest(wheel) != manifest["files"][wheel.name]:
            raise ValueError("Downloaded TestPyPI wheel differs from approved bytes")
        command(python, "-I", "-m", "pip", "install", "--no-index", "--no-deps", wheel)
        version = command(python, "-I", "-c",
                          "import importlib.metadata; print(importlib.metadata.version('pysculpt'))").strip()
        if version != manifest["version"]:
            raise ValueError(f"Installed version mismatch: {version}")
        verify_smoke(root / "venv/bin/pysculpt", manifest["version"], compatibility=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("toggle", "approve", "check", "prepare", "verify"))
    parser.add_argument("--bundle", type=Path, default=Path("bundle"))
    args = parser.parse_args()
    if args.mode == "toggle":
        value = str(enabled(os.environ.get("TEST_PYPI_ENABLED", ""))).lower()
        with open(os.environ["GITHUB_OUTPUT"], "a") as output:
            output.write(f"testpypi={value}\n")
    elif args.mode == "approve":
        approve(args.bundle)
    elif args.mode == "check":
        approved(args.bundle)
    elif args.mode == "prepare":
        upload = prepare(args.bundle, Path("staging-upload"))
        with open(os.environ["GITHUB_OUTPUT"], "a") as output:
            output.write(f"upload={str(upload).lower()}\n")
    else:
        manifest = approved(args.bundle)
        wait_for_inventory(manifest)
        smoke(manifest)


if __name__ == "__main__":
    main()
