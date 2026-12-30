"""Conservative comparison skip decision from NUL-delimited Git paths."""
import json
import os
from pathlib import Path
import subprocess


def eligible(paths, forced=False):
    return bool(paths) and not forced and all(
        path in (b"README.md", b"CONTRIBUTING.md", b"CODE_OF_CONDUCT.md")
        or (path.startswith(b"docs/") and path.endswith(b".md")
            and not path.startswith((b"docs/explanations/", b"docs/references/")))
        for path in paths)


def main():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    base, head = os.environ["BASE_SHA"], os.environ["HEAD_SHA"]
    subprocess.run(["git", "fetch", "--no-tags", "--depth=1", "origin", base], check=True)
    paths = subprocess.check_output(["git", "diff", "--no-renames", "--name-only", "-z", base, head]).split(b"\0")[:-1]
    forced = any(label["name"] == "benchmark-force" for label in event["pull_request"]["labels"])
    skip = eligible(paths, forced)
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        output.write("run=" + ("false" if skip else "true") + "\n")
    if skip:
        directory = Path(os.environ["RUNNER_TEMP"]) / "comparison"
        directory.mkdir()
        report = {"schema_version": 2, "outcome": "skipped", "reason": "documentation_only",
                  "base_sha": base, "head_sha": head, "pr": int(os.environ["PR_NUMBER"]),
                  "run_id": int(os.environ["GITHUB_RUN_ID"]),
                  "attempt": int(os.environ["GITHUB_RUN_ATTEMPT"]), "projects": []}
        (directory / "publication.json").write_text(json.dumps(report))
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
            summary.write("Comparison intentionally skipped: documentation-only changes. "
                          "Apply the benchmark-force label to run comparison.\n")


if __name__ == "__main__":
    main()
