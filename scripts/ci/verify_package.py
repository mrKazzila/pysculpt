"""Verify one native release wheel without assembling publication artifacts."""
import argparse
from email.parser import BytesParser
from pathlib import Path
import tomllib
import zipfile

from scripts.verification.verify_distribution import (
    PLATFORMS, ROOT, VERSION, artifact_names, detect_target, digest,
)
from scripts.verification.verify_python import PYTHONS, verify_matrix


def verify_contents(wheel, target):
    _, wheel_name = artifact_names(target)
    if wheel.name != Path(wheel_name).name:
        raise ValueError(f"Expected {wheel_name}, found {wheel.name}")
    prefix = f"pysculpt-{VERSION}"
    dist_info = f"{prefix}.dist-info"
    executable = "pysculpt.exe" if target.endswith("-msvc") else "pysculpt"
    expected = {
        f"{prefix}.data/scripts/{executable}", f"{dist_info}/licenses/LICENSE",
        *(f"{dist_info}/{name}" for name in ("METADATA", "RECORD", "WHEEL")),
    }
    with zipfile.ZipFile(wheel) as package:
        entries = package.namelist()
        if len(entries) != len(expected) or set(entries) != expected:
            raise ValueError(f"Unexpected wheel inventory: missing {sorted(expected - set(entries))}, "
                             f"extra {sorted(set(entries) - expected)}")
        metadata = BytesParser().parsebytes(package.read(f"{dist_info}/METADATA"))
        project = tomllib.loads((ROOT / "pyproject.toml").read_text(encoding="utf-8"))["project"]
        if (metadata["Name"] != "pysculpt" or metadata["Version"] != VERSION
                or metadata["Requires-Python"] != project["requires-python"]
                or metadata["License-Expression"] != "MIT" or metadata.get_all("Requires-Dist")):
            raise ValueError("Unexpected wheel project metadata")
        tags = BytesParser().parsebytes(package.read(f"{dist_info}/WHEEL"))
        if tags.get_all("Tag") != [f"py3-none-{PLATFORMS[target]}"]:
            raise ValueError("Wheel tags do not match the release platform")
        if package.testzip() is not None:
            raise ValueError("Wheel contains a corrupt member")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=PLATFORMS)
    parser.add_argument("--dist", type=Path, default=ROOT / "dist")
    parser.add_argument("--full", action="store_true", help="use every supported Python minor")
    args = parser.parse_args()
    try:
        target = detect_target()
        if args.target and args.target != target:
            raise ValueError(f"Expected native target {target}, got {args.target}")
        wheel = (args.dist / artifact_names(target)[1]).resolve()
        verify_contents(wheel, target)
        print(f"PASS: {wheel.name} metadata, contents and platform\nSHA256: {digest(wheel)}", flush=True)
        return verify_matrix(wheel, VERSION, pythons=PYTHONS if args.full else (PYTHONS[0], PYTHONS[-1]))
    except (OSError, ValueError, zipfile.BadZipFile) as error:
        print(f"FAIL: {error}", flush=True)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
