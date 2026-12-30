"""Choose the package CI mode and read runner entries from the release workflow."""
import json
import os
from pathlib import Path
import re
import subprocess

from scripts.verification.verify_distribution import PLATFORMS

RELEASE = Path(".github/workflows/release-artifacts.yml")
# These tracked prose files are outside both the wheel metadata and native build.
# New or unrecognized paths get a build until their role is known.
PROSE = frozenset({
    "AGENTS.md", "CHANGELOG.md", "CONTRIBUTING.md", ".github/CODE_OF_CONDUCT.md",
    ".github/SECURITY.md", ".github/pull_request_template.md", "just/README.md",
    "docs/ARCHITECTURE.md", "docs/CONFIGURATION.md", "docs/JSON_OUTPUT.md",
    "docs/RULES.md", "docs/references/STYLEGUIDE.md",
    "docs/references/STYLEGUIDE_EXAMPLES.md", "scripts/README.md",
    "scripts/build/README.md", "scripts/ci/README.md", "scripts/release/README.md",
    "scripts/verification/README.md", "tests/README.md", "tests/acceptance/README.md",
    "tests/fixtures/python_syntax/README.md", "tests/tooling/README.md",
    "tests/tooling/fixtures/publication/README.md",
})
LABEL = "build-all-wheels"
REDUCED_TARGET = "x86_64-unknown-linux-gnu"
HOSTED_RUNNERS = {"macos-15", "macos-15-intel", "ubuntu-24.04", "ubuntu-24.04-arm", "windows-2025"}


def mode(event_name, event, paths=None, *, dispatch_full=False):
    if event_name == "workflow_dispatch":
        return "full" if dispatch_full else "reduced"
    if event_name != "pull_request":
        raise ValueError(f"Unexpected package event: {event_name}")
    action = event.get("action")
    if action in {"labeled", "unlabeled"}:
        if event["label"]["name"] != LABEL:
            return "skip"
        if action == "labeled":
            return "full"
    if any(label["name"] == LABEL for label in event["pull_request"]["labels"]):
        return "full"
    return "skip" if paths and set(paths) <= PROSE else "reduced"


def changed_paths(base):
    # The PR checkout is GitHub's merge commit. Compare it with its first
    # parent, which must be the event's base. No rename detection means both
    # old and new names count when moving a packaging input.
    if not re.fullmatch(r"[a-f0-9]{40}", base):
        return None
    try:
        parent = subprocess.check_output(
            ["git", "rev-parse", "HEAD^1"], text=True, stderr=subprocess.DEVNULL,
        ).strip()
        if parent == base:
            diff = subprocess.check_output(
                ["git", "diff", "--no-renames", "--name-only", "-z", base, "HEAD", "--"],
            )
            return [os.fsdecode(name) for name in diff.split(b"\0") if name]
    except subprocess.CalledProcessError:
        pass
    return None


def matrix(workflow):
    # The release workflow owns the runner mapping. Read its deliberately
    # simple matrix syntax, rejecting shape changes instead of skipping wheels.
    _, delimiter, remainder = workflow.partition("        include:\n")
    if not delimiter:
        raise ValueError("Release workflow has no target matrix")
    block = remainder.split("    runs-on:", 1)[0]
    row = re.compile(r"          - os: ([\w.-]+)\n"
                     r"            target: ([\w.-]+)\n"
                     r"(?:            manylinux: ([\w.-]+)\n)?")
    entries = []
    position = 0
    while match := row.match(block, position):
        os_name, target, manylinux = match.groups()
        if os_name not in HOSTED_RUNNERS:
            raise ValueError(f"Package validation must use a supported hosted runner: {os_name}")
        entry = {"os": os_name, "target": target}
        if manylinux:
            entry["manylinux"] = manylinux
        entries.append(entry)
        position = match.end()
    if (position != len(block) or len(entries) != len(PLATFORMS)
            or {entry["target"] for entry in entries} != PLATFORMS.keys()):
        raise ValueError("Package matrix must match the exact release platforms")
    return entries


def main():
    event_name = os.environ["GITHUB_EVENT_NAME"]
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text(encoding="utf-8"))
    paths = changed_paths(event["pull_request"]["base"]["sha"]) if event_name == "pull_request" else None
    selected = mode(event_name, event, paths, dispatch_full=os.getenv("DISPATCH_FULL") == "true")
    entries = [] if selected == "skip" else matrix(RELEASE.read_text(encoding="utf-8"))
    if selected == "reduced":
        entries = [entry for entry in entries if entry["target"] == REDUCED_TARGET]
    with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as output:
        print(f"mode={selected}", file=output)
        print(f"matrix={json.dumps({'include': entries}, separators=(',', ':'))}", file=output)
    reason = "documentation-only changes" if selected == "skip" else f"{len(entries)} release target(s)"
    with Path(os.environ["GITHUB_STEP_SUMMARY"]).open("a", encoding="utf-8") as summary:
        print(f"## Package validation\n\nMode: **{selected}** ({reason}).", file=summary)


if __name__ == "__main__":
    main()
