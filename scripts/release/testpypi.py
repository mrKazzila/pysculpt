"""Approve the release wheels and reconcile missing TestPyPI uploads."""
import argparse
import json
import os
from pathlib import Path
import shutil

from scripts.verification.registry import TEST_PYPI, fetch_release, release_files
from scripts.verification.verify_distribution import PLATFORMS, VERSION, artifact_names, digest


def build_identity():
    return {"build_run": os.environ["RUN_ID"], "publisher_run": os.environ["GITHUB_RUN_ID"]}


def approve(bundle):
    # Called only after verify_release_build.sh has checked the original bundle.
    source = (bundle / "SOURCE").read_text().splitlines()
    checksums = dict(line.split("  ", 1)[::-1]
                     for line in (bundle / "SHA256SUMS").read_text().splitlines())
    files = {Path(name).name: checksum for name, checksum in checksums.items()
             if name.startswith("python/")}
    manifest = {"version": VERSION, "source": source, "files": files, **build_identity()}
    (bundle / "approval.json").write_text(json.dumps(manifest, sort_keys=True) + "\n")
    return approved(bundle)


def approved(bundle):
    manifest = json.loads((bundle / "approval.json").read_text())
    if manifest["version"] != VERSION or manifest["source"] != [
            os.environ["GITHUB_SHA"], os.environ["GITHUB_REF"]]:
        raise ValueError("Approved distribution source/version mismatch")
    if any(manifest.get(key) != value for key, value in build_identity().items()):
        raise ValueError("Approved build or publisher run mismatch")
    expected = {Path(artifact_names(target)[1]).name for target in PLATFORMS}
    paths = list((bundle / "python").iterdir())
    if (set(manifest["files"]) != expected or {p.name for p in paths} != expected
            or any(p.is_symlink() or not p.is_file() for p in paths)):
        raise ValueError("Unexpected approved distribution contents")
    for path in paths:
        if digest(path) != manifest["files"][path.name]:
            raise ValueError(f"Approved checksum mismatch: {path.name}")
    return manifest


def prepare(bundle, destination):
    manifest = approved(bundle)
    # Fail on API errors; only a genuine 404 proves that the version is absent.
    existing = release_files(TEST_PYPI, manifest, fetch_release(TEST_PYPI, manifest["version"]))
    names = sorted(manifest["files"].keys() - existing.keys())
    destination.mkdir()  # Never reuse stale upload contents.
    for name in names:
        shutil.copyfile(bundle / "python" / name, destination / name)
        if digest(destination / name) != manifest["files"][name]:
            raise ValueError(f"Upload copy mismatch: {name}")
    return bool(names)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("approve", "check", "prepare"))
    parser.add_argument("--bundle", type=Path, default=Path("bundle"))
    args = parser.parse_args()
    if args.mode == "approve":
        approve(args.bundle)
    elif args.mode == "check":
        approved(args.bundle)
    elif args.mode == "prepare":
        upload = prepare(args.bundle, Path("staging-upload"))
        with open(os.environ["GITHUB_OUTPUT"], "a") as output:
            output.write(f"upload={str(upload).lower()}\n")


if __name__ == "__main__":
    main()
