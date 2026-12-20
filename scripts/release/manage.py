"""Render release notes from the versioned public changelog."""
import argparse
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def version(value):
    value = value.removeprefix("v")
    number = r"(?:0|[1-9][0-9]*)"
    identifier = rf"(?:{number}|[0-9]*[A-Za-z-][0-9A-Za-z-]*)"
    if not re.fullmatch(rf"{number}\.{number}\.{number}(?:-{identifier}(?:\.{identifier})*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?", value):
        raise ValueError(f"Invalid semantic version: {value}")
    return value


def changelog(text, requested):
    version(requested)
    sections = list(re.finditer(r"^## (.+)$", text, re.MULTILINE))
    matches = []
    for index, heading in enumerate(sections):
        title = heading[1]
        if re.match(rf"^\[?{re.escape(requested)}\]?(?:\s|$)", title):
            end = sections[index + 1].start() if index + 1 < len(sections) else len(text)
            body = text[heading.end():end].strip()
            if not body or "unreleased" in title.lower():
                raise ValueError("Release changelog must be nonempty and marked released")
            matches.append(body)
    if len(matches) != 1:
        raise ValueError(f"Expected exactly one changelog section for {requested}")
    return matches[0]


def metadata(requested):
    version(requested)
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text())
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
    packages = [p for p in lock["package"] if p["name"] == "pysculpt"]
    if cargo["package"]["version"] != requested or len(packages) != 1 or packages[0]["version"] != requested:
        raise ValueError("Cargo.toml and Cargo.lock must match the requested version")
    return changelog((ROOT / "CHANGELOG.md").read_text(), requested)


def notes(requested):
    body = metadata(requested)
    return (f"{body}\n\n## Installation\n\n"
            f"```sh\npython -m pip install pysculpt=={requested}\n```\n\n"
            "Native binaries for macOS, Linux and Windows and their SHA-256 files "
            "are attached below. Choose the archive for your OS and CPU.\n\n"
            f"[Installation instructions](https://github.com/mrKazzila/pysculpt/blob/v{requested}/docs/INSTALLATION.md)\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    command = commands.add_parser("notes")
    command.add_argument("version", type=version)
    args = parser.parse_args()
    try:
        print(notes(args.version))
    except (ValueError, OSError) as error:
        print(f"Release command failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
