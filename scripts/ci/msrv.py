"""Print the project's minimum Rust toolchain in rustup format."""

import re
import sys
import tomllib
from pathlib import Path


def rust_version(manifest: Path) -> str:
    with manifest.open("rb") as stream:
        package = tomllib.load(stream).get("package", {})
    version = package.get("rust-version") if isinstance(package, dict) else None
    if not isinstance(version, str) or not re.fullmatch(
        r"[1-9][0-9]*\.(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*))?", version
    ):
        raise ValueError("Cargo.toml requires package.rust-version as major.minor[.patch]")
    return version + ".0" if version.count(".") == 1 else version


if __name__ == "__main__":
    try:
        print(rust_version(Path("Cargo.toml")))
    except (OSError, ValueError) as error:
        sys.exit(str(error))
