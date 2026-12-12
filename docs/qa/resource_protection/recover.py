"""Recover the 24 regression inputs from pinned Git blobs without importing Python."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

here = Path(__file__).resolve().parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("faststream", type=Path)
parser.add_argument("payment_processing", type=Path)
parser.add_argument("output", type=Path, help="new directory for verified inputs")
args = parser.parse_args()
projects = {"faststream-clean": ("faststream", args.faststream),
            "payment-processing": ("payment-processing", args.payment_processing)}
corpora = json.loads((here / "total-work-measurements.json").read_text())["corpora"]
files = {}
for row in json.loads((here / "manifest.json").read_text()):
    project, checkout = projects[row["corpus"]]
    revision = corpora[project]["revision"]
    path = Path(row["path"])
    if path.is_absolute() or ".." in path.parts:
        raise ValueError(f"Invalid manifest path {path}")
    blob = subprocess.check_output(["git", "-C", checkout, "cat-file", "blob", f"{revision}:{path.as_posix()}"])
    if hashlib.sha256(blob).hexdigest() != row["sha256"]:
        raise ValueError(f"Fingerprint mismatch for {project}/{path}")
    files[Path(row["corpus"]) / path] = blob

args.output.mkdir()
for path, blob in files.items():
    dest = args.output / path
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_bytes(blob)
print(f"Recovered {len(files)} verified files")
