"""Conservative, serialized recovery of hosted release runner allocation failures."""
import html
import json
import os
from pathlib import Path
import re
import subprocess
import time
from urllib.parse import quote

REPOSITORY = "mrKazzila/pysculpt"
WORKFLOW = ".github/workflows/release-artifacts.yml"
ALLOCATION_FAILURE = "The job was not acquired by Runner of type hosted even after multiple attempts"
# Exact matrix display names and labels, shared across every native target.
TARGETS = {
    "Build artifacts (macos-15, aarch64-apple-darwin)": "macos-15",
    "Build artifacts (macos-15-intel, x86_64-apple-darwin)": "macos-15-intel",
    "Build artifacts (ubuntu-24.04, x86_64-unknown-linux-gnu, x86_64)": "ubuntu-24.04",
    "Build artifacts (ubuntu-24.04-arm, aarch64-unknown-linux-gnu, aarch64)": "ubuntu-24.04-arm",
    "Build artifacts (windows-2025, x86_64-pc-windows-msvc)": "windows-2025",
}
IDENTITY = ("id", "workflow_id", "path", "head_sha", "head_branch", "event", "check_suite_id")


class API:
    def __init__(self, repository):
        self.root = f"repos/{repository}/"

    def get(self, path):
        return json.loads(subprocess.check_output(
            ["gh", "api", self.root + path], text=True, timeout=60))

    def pages(self, path, key=None):
        pages = json.loads(subprocess.check_output(
            ["gh", "api", "--paginate", "--slurp", self.root + path], text=True, timeout=120))
        return [item for page in pages for item in (page[key] if key else page)]

    def rerun(self, job):
        # No automatic HTTP retry: an uncertain POST result requires manual inspection.
        result = subprocess.run(["gh", "api", "--include", "--method", "POST",
                                 self.root + f"actions/jobs/{job}/rerun"],
                                text=True, capture_output=True, timeout=60)
        return {"exit_code": result.returncode, "response": result.stdout, "error": result.stderr}


def validate(run, event, repository, workflow):
    origin = event["workflow_run"]
    if (repository != REPOSITORY or event["repository"]["full_name"] != repository
            or event["action"] != "completed"
            or origin["repository"]["full_name"] != repository
            or run["repository"]["id"] != event["repository"]["id"]
            or run["head_repository"]["id"] != event["repository"]["id"]
            or origin["head_repository"]["id"] != event["repository"]["id"]):
        raise ValueError("Untrusted repository/event")
    if (workflow["path"] != WORKFLOW or workflow["state"] != "active"
            or run["workflow_id"] != workflow["id"] or run["path"] != WORKFLOW
            or any(run[key] != origin[key] for key in IDENTITY)):
        raise ValueError("Stale or mismatched workflow identity")
    if (type(run["id"]) is not int or run["id"] <= 0
            or type(origin["run_attempt"]) is not int or origin["run_attempt"] not in (1, 2, 3)
            or not re.fullmatch(r"[0-9a-f]{40}", run["head_sha"])
            or run["head_commit"]["id"] != run["head_sha"]
            or not isinstance(run["head_branch"], str)
            or run["event"] not in ("push", "workflow_dispatch")
            or (run["event"] == "push" and not run["head_branch"].startswith("v"))):
        raise ValueError("Invalid run, source ref, commit or trigger")
    # Ref syntax is checked without checking out or executing originating code.
    subprocess.run(["git", "check-ref-format", "refs/heads/" + run["head_branch"]],
                   check=True, capture_output=True, timeout=10)


def validate_ref(api, run):
    # Matching refs are required at controller entry; moved/deleted refs fail closed.
    namespace = "tags" if run["event"] == "push" else None
    refs = api.pages("git/matching-refs/" + (namespace + "/" if namespace else ""))
    allowed = {f"refs/{kind}/{run['head_branch']}" for kind in ("heads", "tags")
               if namespace is None or kind == namespace}
    for ref in refs:
        if ref["ref"] not in allowed:
            continue
        obj = ref["object"]
        for _ in range(5):
            if obj["type"] != "tag":
                break
            obj = api.get("git/tags/" + quote(obj["sha"], safe=""))["object"]
        if obj["type"] == "commit" and obj["sha"] == run["head_sha"]:
            return
    raise ValueError("Original ref no longer identifies the original commit")


def classify(api, run, job):
    reason = "ineligible job identity, conclusion, or execution state"
    if (type(job["id"]) is not int or job["id"] <= 0
            or job["name"] not in TARGETS or job["labels"] != [TARGETS[job["name"]]]
            or job["status"] != "completed" or job["conclusion"] not in ("failure", "cancelled")
            or job.get("runner_id") != 0 or job.get("runner_name") != ""
            or job.get("steps") != [] or job["run_id"] != run["id"]
            or type(job["run_attempt"]) is not int
            or not 1 <= job["run_attempt"] <= run["run_attempt"]
            or job["head_sha"] != run["head_sha"]):
        return False, reason
    check = api.get(f"check-runs/{job['id']}")
    if (check["app"]["slug"] != "github-actions" or check["app"]["id"] != 15368
            or check["id"] != job["id"] or check["head_sha"] != run["head_sha"]
            or check["check_suite"]["id"] != run["check_suite_id"]
            or check["name"] != job["name"] or check["conclusion"] != job["conclusion"]
            or check["status"] != "completed"):
        return False, "check identity mismatch"
    annotations = api.pages(f"check-runs/{job['id']}/annotations?per_page=100")
    evidence = [a["message"] for a in annotations if a["annotation_level"] == "failure"]
    # Require the observed service-generated allocation annotation and no other
    # failure evidence. Empty steps prevent a build from forging this annotation.
    confirmed = bool(evidence) and all(
        a["message"] == ALLOCATION_FAILURE and a["path"] == ".github"
        for a in annotations if a["annotation_level"] == "failure")
    return confirmed, ("confirmed hosted allocation failure: " if confirmed else
                       "unknown/cancellation; no exclusive allocation evidence: ") + json.dumps(evidence)


def recover(api, event, repository, record, pause=time.sleep, clock=time.monotonic,
            window=3 * 60 * 60):
    origin = event["workflow_run"]
    if type(origin["id"]) is not int or origin["id"] <= 0:
        raise ValueError("Invalid run ID")
    path = f"actions/runs/{origin['id']}"
    workflow = api.get("actions/workflows/release-artifacts.yml")
    run = api.get(path)
    validate(run, event, repository, workflow)
    if run["run_attempt"] != origin["run_attempt"] or run["status"] != "completed":
        record({"decision": "No retry: stale event or active run", "attempt": run["run_attempt"]})
        return
    validate_ref(api, run)
    deadline = clock() + window
    expected_attempt = run["run_attempt"]
    while True:
        validate(run, event, repository, workflow)
        if run["run_attempt"] != expected_attempt:
            record({"decision": "Stopped: external rerun or unexpected attempt", "attempt": run["run_attempt"]})
            return
        if run["status"] != "completed":
            if clock() >= deadline:
                record({"decision": "Observation window ended; original run left untouched",
                        "final_status": run["status"], "attempt": expected_attempt})
                return
            pause(30)
            run = api.get(path)
            continue
        # Latest execution of every job includes untouched failures from earlier
        # attempts. Attempt-specific listings can omit those after a partial rerun.
        jobs = api.pages(path + "/jobs?filter=latest&per_page=100", "jobs")
        classified = [(job, *classify(api, run, job)) for job in sorted(jobs, key=lambda j: j["id"])]
        record({"attempt": expected_attempt, "remaining_attempts": max(0, 3 - expected_attempt),
                "jobs": [{"id": job["id"], "name": job["name"], "eligible": yes,
                          "conclusion": job["conclusion"], "runner_id": job.get("runner_id"),
                          "labels": job["labels"], "executed_steps": len(job.get("steps", [])),
                          "classification": reason} for job, yes, reason in classified],
                "final_status": run["conclusion"]})
        candidates = [job for job, yes, _ in classified if yes]
        if (run["conclusion"] not in ("failure", "cancelled") or not candidates
                or expected_attempt >= 3 or clock() >= deadline):
            record({"decision": "No retry; success, no confirmed allocation failure, or budget exhausted"})
            return
        # A workflow-wide cancellation is ambiguous even if one job previously
        # received an allocation annotation. The observed incident was failure.
        if run["conclusion"] == "cancelled":
            record({"decision": "No retry: workflow cancellation requires manual inspection"})
            return
        pause(45)
        current = api.get(path)
        validate(current, event, repository, workflow)
        if current != run:
            record({"decision": "No retry: workflow changed during backoff"})
            return
        job = candidates[0]
        live_job = api.get(f"actions/jobs/{job['id']}")
        if not classify(api, current, live_job)[0]:
            record({"decision": "No retry: job evidence changed during backoff"})
            return
        response = api.rerun(job["id"])
        record({"decision": "Selective job rerun requested; release is not yet successful",
                "job_id": job["id"], "api": response})
        if response["exit_code"] or not re.search(r"HTTP/\S+ 201\b", response["response"]):
            raise RuntimeError("Rerun request failed or response is uncertain; inspect manually")
        expected_attempt += 1
        # Do not repeat the POST while GitHub makes the new attempt visible.
        for _ in range(20):
            pause(15)
            run = api.get(path)
            if run["run_attempt"] != expected_attempt - 1:
                break
        else:
            raise RuntimeError("Rerun accepted but not visible; no further POST issued")


def main():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
        def record(value):
            summary.write("<pre>" + html.escape(json.dumps(value, indent=2)) + "</pre>\n")
            summary.flush()
        record({"original_run_id": event.get("workflow_run", {}).get("id"),
                "event_attempt": event.get("workflow_run", {}).get("run_attempt")})
        # A manually rerun controller could repeat a POST whose response was lost.
        # Recovery is done on the original release run, never this controller.
        if os.environ["CONTROLLER_ATTEMPT"] != "1":
            record({"final_status": "No retry: controller reruns require manual recovery of the original run"})
            return
        try:
            recover(API(os.environ["GITHUB_REPOSITORY"]), event,
                    os.environ["GITHUB_REPOSITORY"], record)
        except Exception as error:
            record({"final_status": "Controller stopped; manual inspection required", "error": str(error)})
            raise


if __name__ == "__main__":
    main()
