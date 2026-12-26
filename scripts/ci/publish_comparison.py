"""Publish bounded comparison data from a completed pull-request workflow."""

import hashlib
import io
import json
import math
import os
from pathlib import Path
import re
import subprocess
import sys
import zipfile

MARKER = "<!-- pysculpt-ci-comparison -->"
PERCENT_KEYS = ("cold_seconds", "warm_seconds", "cold_rss_kib", "warm_rss_kib", "warm_instructions")
STATUSES = {"timeout", "crash", "unexpected_exit", "malformed_output", "processing_error",
            "warmup_failed", "unstable_output"}
ZIP_LIMIT = 128 * 1024
REPORT_LIMIT = 64 * 1024


def gh(endpoint, *options, data=None):
    return subprocess.run(
        ["gh", "api", endpoint, *options],
        input=json.dumps(data).encode() if data is not None else None,
        stdout=subprocess.PIPE, check=True, timeout=60,
    ).stdout


def api(endpoint, *options):
    return json.loads(gh(endpoint, *options))


def positive_id(value):
    if type(value) is not int or value < 1:
        raise ValueError("invalid GitHub ID")
    return value


def sha(value):
    if not isinstance(value, str) or not re.fullmatch(r"[a-f0-9]{40}", value):
        raise ValueError("invalid commit identity")
    return value


def read_artifact(content):
    if len(content) > ZIP_LIMIT:
        raise ValueError("comparison archive exceeds the download limit")
    with zipfile.ZipFile(io.BytesIO(content)) as archive:
        entries = archive.infolist()
        if (len(entries) != 1 or entries[0].filename != "publication.json"
                or entries[0].file_size > REPORT_LIMIT):
            raise ValueError("unexpected comparison archive contents")
        with archive.open(entries[0]) as stream:
            report = stream.read(REPORT_LIMIT + 1)
    if len(report) > REPORT_LIMIT:
        raise ValueError("comparison report exceeds the size limit")
    return json.loads(report)


def validate_identity(run, repo_id, workflow_id, event_run):
    if (run["id"] != event_run["id"] or run["run_attempt"] != event_run["run_attempt"]
            or run["workflow_id"] != workflow_id or run["repository"]["id"] != repo_id
            or run["path"].split("@", 1)[0] != ".github/workflows/ci-compare.yml"
            or run["event"] != "pull_request" or run["status"] != "completed"
            or run["conclusion"] != "success"):
        raise ValueError("comparison run identity did not match")


def validate_pull(report, run, pull, repo_id):
    if (type(report["schema_version"]) is not int or report["schema_version"] != 1
            or positive_id(report["run_id"]) != run["id"]
            or positive_id(report["attempt"]) != run["run_attempt"]
            or positive_id(report["pr"]) != pull["number"]
            or pull["state"] != "open" or pull["base"]["ref"] != "main"
            or pull["base"]["repo"]["id"] != repo_id
            or sha(report["base_sha"]) != pull["base"]["sha"]
            or sha(report["head_sha"]) != pull["head"]["sha"]
            or report["head_sha"] != run["head_sha"]
            or pull["head"]["ref"] != run["head_branch"]
            or pull["head"]["repo"]["id"] != run["head_repository"]["id"]):
        raise ValueError("comparison report is stale or does not match the pull request")
    linked_pulls = run["pull_requests"]
    if linked_pulls and not any(link["number"] == pull["number"] for link in linked_pulls):
        raise ValueError("run was associated with a different pull request")


def count(value, minimum=0):
    if type(value) is not int or not minimum <= value <= 10**9:
        raise ValueError("invalid comparison counter")
    return value


def render(report, run_id, repository):
    projects = report["projects"]
    if not isinstance(projects, list) or not 1 <= len(projects) <= 30:
        raise ValueError("invalid comparison project list")
    lines = [
        MARKER, "### pysculpt comparison", "",
        f"BASE `{sha(report['base_sha'])}` · HEAD `{sha(report['head_sha'])}`",
        "", "Measurements and diagnostic counts were produced by the PR comparison run.",
        "", "| Project | Added / removed / changed / unchanged | Checked files Δ | Cold time | Warm time | Cold RSS | Warm RSS | Instructions | Status |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---|",
    ]
    for item in projects:
        name = item["name"]
        if not isinstance(name, str) or not re.fullmatch(r"[A-Za-z0-9 -]{1,60}", name):
            raise ValueError("invalid project name")
        revision = sha(item["revision"])[:12]
        metrics = []
        for key in PERCENT_KEYS:
            value = item["delta_percent"][key]
            if value is not None and (type(value) not in (int, float)
                                      or not -100 <= value <= 10**9 or not math.isfinite(value)):
                raise ValueError("invalid measurement delta")
            metrics.append("Unavailable" if value is None else f"{value:+.2f}%")
        diagnostics = item["diagnostics"]
        if diagnostics is not None and (not isinstance(diagnostics, list) or len(diagnostics) != 4):
            raise ValueError("invalid diagnostics summary")
        checked = item["checked_files_delta"]
        checked = "Unavailable" if checked is None else f"{count(checked, -10**9):+d}"
        statuses = item["statuses"]
        if not isinstance(statuses, list) or len(statuses) > len(STATUSES) or set(statuses) - STATUSES:
            raise ValueError("invalid project status")
        lines.append("| " + " | ".join([
            f"{name} (`{revision}`)",
            "Unavailable" if diagnostics is None else " / ".join(str(count(value)) for value in diagnostics),
            checked, *metrics, ", ".join(sorted(set(statuses))) or "OK",
        ]) + " |")
    lines += ["", f"[Full comparison artifacts](https://github.com/{repository}/actions/runs/{run_id})"]
    return "\n".join(lines)


def publish(event, repository):
    event_run = event["workflow_run"]
    run_id = positive_id(event_run["id"])
    repo_id = positive_id(event["repository"]["id"])
    if event["action"] != "completed" or event["repository"]["full_name"] != repository:
        raise ValueError("unexpected publisher event")
    root = f"repos/{repository}"
    run_endpoint = f"{root}/actions/runs/{run_id}"
    run = api(run_endpoint)
    workflow_id = api(f"{root}/actions/workflows/ci-compare.yml")["id"]
    validate_identity(run, repo_id, workflow_id, event_run)

    name = f"comparison-publication-{run_id}-{run['run_attempt']}"
    listed = api(f"{run_endpoint}/artifacts?name={name}&per_page=100")
    if listed["total_count"] != 1 or len(listed["artifacts"]) != 1:
        raise ValueError("expected one comparison publication artifact")
    artifact = listed["artifacts"][0]
    if (artifact["name"] != name or artifact["expired"]
            or not 0 < artifact["size_in_bytes"] <= ZIP_LIMIT):
        raise ValueError("unexpected comparison artifact metadata")
    artifact_id = positive_id(artifact["id"])
    content = gh(f"{root}/actions/artifacts/{artifact_id}/zip")
    if len(content) > ZIP_LIMIT or artifact["digest"] != f"sha256:{hashlib.sha256(content).hexdigest()}":
        raise ValueError("comparison artifact failed digest verification")
    report = read_artifact(content)
    pr = positive_id(report["pr"])
    pull_endpoint = f"{root}/pulls/{pr}"
    validate_pull(report, run, api(pull_endpoint), repo_id)
    body = render(report, run_id, repository)
    comments_endpoint = f"{root}/issues/{pr}/comments"
    comments = api(comments_endpoint, "--paginate", "--slurp")
    matching = [comment for page in comments for comment in page
                if comment["user"]["login"] == "github-actions[bot]"
                and comment["body"].startswith(MARKER + "\n")]
    if len(matching) > 1:
        raise ValueError("found multiple existing bot comparison comments")
    if matching:
        # Keep a late rerun of an older run from replacing a newer report.
        urls = re.findall(r"^\[Full comparison artifacts\]\(https://github\.com/"
                          + re.escape(repository) + r"/actions/runs/([1-9][0-9]*)\)$",
                          matching[0]["body"], flags=re.MULTILINE)
        if len(urls) != 1:
            raise ValueError("existing comparison comment has no unique run link")
        previous = api(f"{root}/actions/runs/{int(urls[0])}")
        if previous["workflow_id"] != workflow_id:
            raise ValueError("existing comparison comment refers to another workflow")
        if previous["run_number"] > run["run_number"]:
            raise ValueError("a newer comparison has already been published")

    # Recheck both identities immediately before the write.
    validate_identity(api(run_endpoint), repo_id, workflow_id, event_run)
    validate_pull(report, run, api(pull_endpoint), repo_id)
    if matching:
        comment_id = positive_id(matching[0]["id"])
        gh(f"{root}/issues/comments/{comment_id}", "-X", "PATCH", "--input", "-", data={"body": body})
    else:
        gh(comments_endpoint, "-X", "POST", "--input", "-", data={"body": body})


if __name__ == "__main__":
    try:
        event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text(encoding="utf-8"))
        publish(event, os.environ["GITHUB_REPOSITORY"])
    except (OSError, ValueError, KeyError, TypeError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        # Avoid logging untrusted fields as GitHub workflow commands.
        sys.exit(f"Comparison publication refused ({type(error).__name__})")
