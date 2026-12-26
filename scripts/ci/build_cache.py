"""Exact build identity and integrity checks for trusted BASE caches."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess


def identity(source, revision):
    def command(*args):
        return subprocess.check_output(args, cwd=source, text=True).strip()
    return {"revision": revision, "rustc": command("rustc", "+stable", "-vV"),
            "cargo": command("cargo", "+stable", "-V"),
            "lock": hashlib.sha256((source / "Cargo.lock").read_bytes()).hexdigest(),
            "system": platform.system(), "architecture": platform.machine(),
            "image": [os.environ.get(k) for k in ("ImageOS", "ImageVersion")],
            "profile": "release", "features": "default", "target": "host",
            "environment": {k: v for k, v in os.environ.items()
                            if k.startswith(("CARGO_", "RUST", "CC", "CFLAGS", "LDFLAGS"))}}


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True).encode()).hexdigest()


def valid(directory, expected):
    try:
        metadata = json.loads((directory / "identity.json").read_text())
        return metadata == {"identity": expected, "sha256": hashlib.sha256(
            (directory / "pysculpt").read_bytes()).hexdigest()}
    except (OSError, ValueError):
        return False


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("key", "verify", "seal"))
    parser.add_argument("source", type=Path)
    parser.add_argument("revision")
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    expected = identity(args.source, args.revision)
    if args.mode == "key":
        print("benchmark-base-v1-" + digest(expected))
    elif args.mode == "verify":
        print("true" if valid(args.directory, expected) else "false")
    else:
        (args.directory / "identity.json").write_text(json.dumps({
            "identity": expected, "sha256": hashlib.sha256(
                (args.directory / "pysculpt").read_bytes()).hexdigest()}))


if __name__ == "__main__":
    main()
