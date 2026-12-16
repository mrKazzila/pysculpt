"""Small maintainer release commands; no builds or implicit publication."""
import argparse
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def run(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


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


def prepare(requested):
    metadata(requested)
    if run("git", "status", "--porcelain", "--untracked-files=all"):
        raise ValueError("Working tree must be clean")
    if run("git", "branch", "--show-current") != "main":
        raise ValueError("Release branch must be main")
    commit = run("git", "rev-parse", "HEAD")
    remote = run("git", "ls-remote", "--exit-code", "origin", "refs/heads/main").split()
    if not remote or remote[0] != commit:
        raise ValueError("Local main must match origin main")
    tag = f"refs/tags/v{requested}"
    if run("git", "tag", "--list", f"v{requested}") or run("git", "ls-remote", "origin", tag):
        raise ValueError(f"Tag already exists: {tag}")
    return commit


def notes(requested):
    body = metadata(requested)
    return (f"{body}\n\n## Installation\n\n"
            f"```sh\npython -m pip install pysculpt=={requested}\n```\n\n"
            "Native binaries for macOS, Linux and Windows and their SHA-256 files "
            "are attached below. Choose the archive for your OS and CPU.\n\n"
            f"[Installation instructions](https://github.com/mrKazzila/pysculpt/blob/v{requested}/docs/INSTALLATION.md)\n")


def run_id(value):
    if not re.fullmatch(r"[1-9][0-9]*", value):
        raise ValueError("An exact positive build run ID is required")
    return value


def execute(*args):
    # Inherit output for logs and interactive commands; preserve failure status.
    subprocess.run(args, cwd=ROOT, check=True)


def download(build_run):
    build_run = run_id(build_run)
    bundle = ROOT / "bundle"
    if bundle.exists() or bundle.is_symlink():
        raise ValueError("bundle already exists; move it aside before downloading another build")
    data = json.loads(run("gh", "run", "view", build_run, "--json", "workflowName,status,conclusion"))
    if data != {"workflowName": "Prepare release artifacts", "status": "completed", "conclusion": "success"}:
        raise ValueError("Run must be a successful completed Prepare release artifacts build")
    # Exclusive creation also guards against another download racing this one.
    # Keep partial downloads on failure: a retry must never merge artifacts.
    bundle.mkdir()
    execute("gh", "run", "download", build_run, "--name", "distribution", "--dir", "bundle")


def finalize(requested):
    tag = f"v{version(requested)}"
    def require_draft():
        data = json.loads(run("gh", "release", "view", tag, "--json", "isDraft,tagName"))
        if data != {"isDraft": True, "tagName": tag}:
            raise ValueError(f"Expected an existing draft release for {tag}")
    require_draft()
    expected = f"publish {tag}"
    if input(f"Publish GitHub Release {tag}? Type '{expected}': ") != expected:
        raise ValueError("GitHub Release publication cancelled")
    require_draft()
    execute("gh", "release", "edit", tag, "--draft=false")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("tag", "build", "publish", "notes", "view", "open", "finalize"):
        command = commands.add_parser(name)
        command.add_argument("version", type=version)
        if name == "publish":
            command.add_argument("build_run", type=run_id)
    commands.add_parser("runs")
    for name in ("watch", "logs", "download"):
        commands.add_parser(name).add_argument("build_run", type=run_id)
    args = parser.parse_args()
    try:
        if args.command == "notes":
            print(notes(args.version))
        elif args.command == "tag":
            commit = prepare(args.version)
            expected = f"push v{args.version}"
            if input(f"Create annotated v{args.version} at {commit} and push only this tag? Type '{expected}': ") != expected:
                raise ValueError("Tag creation cancelled")
            if prepare(args.version) != commit:
                raise ValueError("HEAD changed during confirmation")
            run("git", "tag", "-a", f"v{args.version}", commit, "-m", f"pysculpt v{args.version}")
            run("git", "push", "origin", f"refs/tags/v{args.version}:refs/tags/v{args.version}")
        elif args.command == "publish":
            run("gh", "workflow", "run", "publish-pypi.yml", "--ref", f"v{args.version}", "-f", f"build_run={args.build_run}")
        elif args.command == "build":
            execute("gh", "workflow", "run", "release-artifacts.yml", "--ref", f"v{args.version}")
        elif args.command == "runs":
            execute("gh", "run", "list", "--workflow", "release-artifacts.yml", "--limit", "20")
        elif args.command == "watch":
            execute("gh", "run", "watch", args.build_run, "--exit-status")
        elif args.command == "logs":
            execute("gh", "run", "view", args.build_run, "--log-failed")
        elif args.command == "download":
            download(args.build_run)
        elif args.command == "finalize":
            finalize(args.version)
        else:
            execute("gh", "release", "view", f"v{args.version}", *(["--web"] if args.command == "open" else []))
    except (ValueError, OSError, subprocess.CalledProcessError, EOFError) as error:
        print(f"Release command failed: {error}", file=sys.stderr)
        return error.returncode if isinstance(error, subprocess.CalledProcessError) else 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
