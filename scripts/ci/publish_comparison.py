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
            "warmup_failed", "unstable_output", "unchanged_errors", "new_errors",
            "errors_resolved", "changed_errors", "workload_changed"}
ZIP_LIMIT = 128 * 1024
REPORT_LIMIT = 64 * 1024


STATUS_LABELS = {
    "new_errors": "New processing errors", "errors_resolved": "Processing errors resolved",
    "changed_errors": "Processing errors changed", "processing_error": "Processing errors",
    "malformed_output": "Invalid output", "timeout": "Timeout", "crash": "Crash",
    "workload_changed": "Workload changed", "unstable_output": "Unstable output",
    "unexpected_exit": "Unexpected exit", "warmup_failed": "Warmup failed",
}
INSTRUCTION_NOTE = "N/A: hardware instruction counters may be unavailable on GitHub-hosted runners."


def safe_text(value):
    """Encode every Markdown punctuation character as well as HTML metacharacters.

    Numeric entities prevent links, mentions, tables and HTML from PR data.
    Newlines and control characters cannot introduce new report structure.
    """
    return "".join(c if c.isalnum() or c == " " else f"&#{ord(c)};"
                   for c in str(value) if ord(c) >= 32 and ord(c) != 127)


def status_label(item):
    diagnostics = item["diagnostics"]
    labels = []
    if diagnostics is not None:
        label = "Diagnostics changed" if any(diagnostics[:3]) else "No diagnostic changes"
        errors = item.get("processing_error_counts")
        if errors and errors["base"] and errors["base"] == errors["unchanged"] == errors["head"]:
            label += f" · {errors['base']} existing errors"
        labels.append(label)
    if item.get("processing_error_counts") is None and item.get("processing_error_examples"):
        labels.append("Observed processing errors")
    labels.extend(STATUS_LABELS[s] for s in sorted(set(item["statuses"]))
                  if s != "unchanged_errors")
    return "; ".join(labels) or "Comparison unavailable"


def error_details(item, transitions=None):
    """Render bounded examples; use exact transitions only with full comparison data."""
    errors = item.get("processing_error_counts")
    if not errors and not item.get("processing_error_examples"):
        return []
    if errors is not None and not (errors["base"] or errors["head"]):
        return []
    base, head = (errors[key] if errors is not None else "unavailable" for key in ("base", "head"))
    counts = ("; ".join(f"{label}: {errors[key]}" for key, label in (
        ("unchanged", "Existing"), ("added", "New"), ("removed", "Removed"), ("changed", "Changed")))
        if errors is not None else "Processing-error comparison unavailable; sampled errors were observed.")
    lines = ["", "<details>", f"<summary>{safe_text(item['name'])} processing errors "
             f"(BASE {base} / HEAD {head})</summary>", "", counts, "",
             ("Up to 3 sampled identities. The publication schema does not associate individual "
              "samples with BASE or HEAD; use detailed JSON for exact transitions."
              if transitions is None else "Up to 3 sampled identities; see detailed JSON for all transitions."), ""]
    categories = [(key, label) for key, label in (("unchanged", "Existing"), ("added", "New"),
                  ("removed", "Removed"), ("changed", "Changed")) if errors is not None and errors[key]]
    sample_label = categories[0][1] if len(categories) == 1 else "Transition unavailable in publication sample"
    examples = ([(sample_label, e) for e in item.get("processing_error_examples", [])]
                if transitions is None else transitions[:3])
    for transition, example in examples:
        path = "Path unavailable" if example["path"] is None else safe_text(example["path"])
        location = "Structured location unavailable"
        if example["line"] is not None:
            location = f"line {example['line']}"
            if example["column"] is not None:
                location += f", column {example['column']}"
            else:
                location += ", column unavailable"
        elif example["column"] is not None:
            location = f"line unavailable, column {example['column']}"
        lines.append(f"- {safe_text(transition)}: {path} — {location}: {safe_text(example['message'])} "
                     f"({safe_text(example['kind'])})")
    lines += ["", "See detailed JSON in the full comparison artifacts.", "", "</details>"]
    return lines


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
    if (type(report["schema_version"]) is not int or report["schema_version"] not in (1, 2)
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


def validate_publication(report):
    """Validate each wire version separately before rendering untrusted data."""
    version = report["schema_version"]
    if type(version) is not int or version not in (1, 2):
        raise ValueError("unsupported publication schema")
    common = {"schema_version", "base_sha", "head_sha", "pr", "run_id", "attempt", "projects"}
    expected = common if version == 1 else common | {"outcome"}
    if version == 2 and report.get("outcome") == "skipped":
        expected |= {"reason"}
    if set(report) != expected:
        raise ValueError("invalid publication fields")
    for key in ("base_sha", "head_sha"):
        sha(report[key])
    for key in ("pr", "run_id", "attempt"):
        positive_id(report[key])
    if version == 2:
        if report["outcome"] == "skipped":
            if report["reason"] != "documentation_only" or report["projects"] != []:
                raise ValueError("invalid intentional skip")
            return
        if report["outcome"] != "completed":
            raise ValueError("invalid publication outcome")
    projects = report["projects"]
    if not isinstance(projects, list) or not 1 <= len(projects) <= 30:
        raise ValueError("invalid comparison project list")
    legacy = {"timeout", "crash", "unexpected_exit", "malformed_output", "processing_error",
              "warmup_failed", "unstable_output"}
    statuses = legacy if version == 1 else STATUSES
    fields = {"name", "revision", "delta_percent", "statuses", "diagnostics", "checked_files_delta"}
    for project in projects:
        required = fields if version == 1 else fields | {"failed_files", "processing_error_counts", "processing_error_examples"}
        if not isinstance(project, dict) or set(project) != required:
            raise ValueError("invalid project fields")
        values = project["statuses"]
        if (not isinstance(values, list) or any(not isinstance(value, str) for value in values)
                or len(values) != len(set(values)) or set(values) - statuses):
            raise ValueError("invalid project status")
        if not isinstance(project["delta_percent"], dict) or set(project["delta_percent"]) != set(PERCENT_KEYS):
            raise ValueError("invalid metric fields")
        if version == 2:
            errors = project["processing_error_counts"]
            if (project["diagnostics"] is None) != (errors is None):
                raise ValueError("inconsistent completed diagnostics")
            if errors is not None and (not isinstance(errors, dict) or set(errors) != {"base", "head", "unchanged", "added", "removed", "changed"}):
                raise ValueError("invalid processing-error counts")
            error_statuses = {"unchanged_errors", "new_errors", "errors_resolved", "changed_errors"}
            expected_status = set()
            if errors is not None:
                for value in errors.values():
                    count(value)
                if errors["changed"] or (errors["added"] and errors["removed"]):
                    expected_status = {"changed_errors"}
                elif errors["added"]:
                    expected_status = {"new_errors"}
                elif errors["removed"]:
                    expected_status = {"errors_resolved"}
                elif errors["base"]:
                    expected_status = {"unchanged_errors"}
            if set(values) & error_statuses != expected_status:
                raise ValueError("inconsistent processing-error status")
            if "processing_error" in values:
                raise ValueError("legacy processing status in v2")
            if (errors is None or expected_status & {"new_errors", "errors_resolved", "changed_errors"}) and any(value is not None for value in project["delta_percent"].values()):
                raise ValueError("incomparable performance metrics")


def render(report, run_id, repository):
    validate_publication(report)
    if report.get("outcome") == "skipped":
        if report["schema_version"] != 2 or report.get("reason") != "documentation_only" or report["projects"] != []:
            raise ValueError("invalid intentional skip")
        return (MARKER + "\n### pysculpt comparison\n\n"
                "Intentionally skipped: documentation-only changes. "
                "Apply the `benchmark-force` label to run comparison.\n\n"
                f"[Full comparison artifacts](https://github.com/{repository}/actions/runs/{run_id})")
    if report.get("schema_version", 1) == 2 and report.get("outcome") != "completed":
        raise ValueError("invalid comparison outcome")
    projects = report["projects"]
    if not isinstance(projects, list) or not 1 <= len(projects) <= 30:
        raise ValueError("invalid comparison project list")
    file_header = "Failed files BASE / HEAD" if report.get("schema_version", 1) == 2 else "Checked files Δ"
    lines = [
        MARKER, "### pysculpt comparison", "",
        f"BASE `{sha(report['base_sha'])}` · HEAD `{sha(report['head_sha'])}`",
        "", "Measurements and diagnostic counts were produced by the PR comparison run.",
        "", f"| Project | Added / removed / changed / unchanged | {file_header} | Cold time | Warm time | Cold RSS | Warm RSS | Instructions | Status |",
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
            metrics.append(("N/A" if key == "warm_instructions" else "Unavailable")
                           if value is None else f"{value:+.2f}%")
        diagnostics = item["diagnostics"]
        if diagnostics is not None and (not isinstance(diagnostics, list) or len(diagnostics) != 4):
            raise ValueError("invalid diagnostics summary")
        checked = item["checked_files_delta"]
        checked = "Unavailable" if checked is None else f"{count(checked, -10**9):+d}"
        if report.get("schema_version", 1) == 2:
            failed = item["failed_files"]
            if not isinstance(failed, list) or len(failed) != 2:
                raise ValueError("invalid failed-file counts")
            checked = " / ".join("Unavailable" if v is None else str(count(v)) for v in failed)
            errors = item["processing_error_counts"]
            if errors is not None:
                if not isinstance(errors, dict) or set(errors) != {"base", "head", "unchanged", "added", "removed", "changed"}:
                    raise ValueError("invalid processing-error counts")
                for value in errors.values():
                    count(value)
                if (errors["base"] != errors["unchanged"] + errors["removed"] + errors["changed"]
                        or errors["head"] != errors["unchanged"] + errors["added"] + errors["changed"]):
                    raise ValueError("inconsistent processing-error counts")
        statuses = item["statuses"]
        if not isinstance(statuses, list) or len(statuses) > len(STATUSES) or set(statuses) - STATUSES:
            raise ValueError("invalid project status")
        lines.append("| " + " | ".join([
            f"{name} (`{revision}`)",
            "Unavailable" if diagnostics is None else " / ".join(str(count(value)) for value in diagnostics),
            checked, *metrics, status_label(item),
        ]) + " |")
    for item in projects:
        examples = item.get("processing_error_examples", [])
        if not isinstance(examples, list) or len(examples) > 3:
            raise ValueError("invalid processing-error examples")
        for example in examples:
            if not isinstance(example, dict) or set(example) != {"path", "kind", "message", "line", "column"}:
                raise ValueError("invalid processing-error example")
            for key in ("path", "kind", "message"):
                if key == "path" and example[key] is None:
                    continue
                if not isinstance(example[key], str) or len(example[key]) > 160:
                    raise ValueError("invalid processing-error text")
            for key in ("line", "column"):
                if example[key] is not None:
                    count(example[key], 1)
        lines.extend(error_details(item))
    lines += ["", INSTRUCTION_NOTE, "Performance measurements are informational; no regression thresholds are evaluated."]
    lines += ["", f"[Full comparison artifacts](https://github.com/{repository}/actions/runs/{run_id})"]
    body = "\n".join(lines)
    if len(body) > 60000:
        raise ValueError("comparison comment exceeds the rendering limit")
    return body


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
