"""Validate the full bundle shape and record its source and SHA-256 checksums."""
import hashlib
from pathlib import Path
import sys
import tomllib

bundle = Path(sys.argv[1])
commit, source_ref = sys.argv[2:]
version = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
if source_ref.startswith("refs/tags/") and source_ref != f"refs/tags/v{version}":
    raise SystemExit(f"Release tag {source_ref} does not match Cargo.toml version {version}")
prefix = f"pysculpt-{version}"
platforms = {
    "aarch64-apple-darwin": "macosx_11_0_arm64",
    "x86_64-apple-darwin": "macosx_11_0_x86_64",
    "x86_64-unknown-linux-gnu": "manylinux_2_28_x86_64",
    "aarch64-unknown-linux-gnu": "manylinux_2_28_aarch64",
    "x86_64-pc-windows-msvc": "win_amd64",
}
expected = set()
for target, wheel_platform in platforms.items():
    ext = "zip" if "windows" in target else "tar.gz"
    archive = f"native/{prefix}-{target}.{ext}"
    expected.update((archive, f"{archive}.sha256", f"python/{prefix}-py3-none-{wheel_platform}.whl"))
actual = {file.relative_to(bundle).as_posix() for file in bundle.rglob("*") if file.is_file()}
if actual != expected:
    raise SystemExit(f"Missing files: {sorted(expected - actual)}; unexpected: {sorted(actual - expected)}")


def sha256(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


(bundle / "SOURCE").write_text(f"{commit}\n{source_ref}\n", encoding="utf-8")
with (bundle / "SHA256SUMS").open("x", encoding="ascii", newline="\n") as checksums:
    for name in sorted(expected | {"SOURCE"}):
        checksums.write(f"{sha256(bundle / name)}  {name}\n")
