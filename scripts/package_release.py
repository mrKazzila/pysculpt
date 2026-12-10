"""Prepare a local archive and SHA-256; never publish. Requires Python 3.11+."""
import argparse
import hashlib
from pathlib import Path
import subprocess
import tarfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TARGETS = {
    "aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu", "x86_64-pc-windows-msvc",
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True, choices=sorted(TARGETS))
    args = parser.parse_args()
    metadata = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]
    name, version = metadata["name"], metadata["version"]
    windows = args.target.endswith("windows-msvc")
    executable = name + (".exe" if windows else "")
    binary = ROOT / "target" / args.target / "release" / executable
    output = subprocess.check_output([binary, "--version"], text=True).strip()
    if output != f"{name} {version}":
        parser.error(f"binary version mismatch: {output}")
    stem = f"{name}-{version}-{args.target}"
    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    archive = dist / (stem + (".zip" if windows else ".tar.gz"))
    entries = [(binary, executable), (ROOT / "LICENSE", "LICENSE"),
               (ROOT / "docs/INSTALLATION.md", "INSTALLATION.md")]
    if windows:
        with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_DEFLATED) as out:
            for source, filename in entries:
                out.write(source, f"{stem}/{filename}")
    else:
        with tarfile.open(archive, "x:gz") as out:
            for source, filename in entries:
                out.add(source, arcname=f"{stem}/{filename}")
    checksum = hashlib.sha256(archive.read_bytes()).hexdigest()
    with Path(str(archive) + ".sha256").open("x", encoding="utf-8") as out:
        out.write(f"{checksum}  {archive.name}\n")
    print(archive.name)
    print(checksum)


if __name__ == "__main__":
    main()
