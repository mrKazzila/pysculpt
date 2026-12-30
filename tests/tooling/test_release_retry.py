"""Offline GitHub responses exercise allocation recovery without requesting reruns."""
from copy import deepcopy
import json
import os
from pathlib import Path
import re
import tempfile
import unittest
from unittest.mock import patch

from scripts.ci import release_retry as retry


def run(attempt=1, **values):
    result = dict(id=42, run_attempt=attempt, workflow_id=7, path=retry.WORKFLOW,
                  head_sha="a" * 40, head_branch="main", event="workflow_dispatch",
                  check_suite_id=8, head_commit={"id": "a" * 40},
                  repository={"id": 9, "full_name": retry.REPOSITORY},
                  head_repository={"id": 9}, status="completed", conclusion="failure")
    return dict(result, **values)


def event(source=None):
    return dict(action="completed", repository={"id": 9, "full_name": retry.REPOSITORY},
                workflow_run=source or run())


def job(index=0, attempt=1, **values):
    name = list(retry.TARGETS)[index]
    return dict(dict(id=100 + index, name=name, labels=[retry.TARGETS[name]],
                     status="completed", conclusion="cancelled", runner_id=0,
                     runner_name="", steps=[], run_id=42, run_attempt=attempt,
                     head_sha="a" * 40), **values)


class GitHub:
    """Model partial reruns: successful and untouched jobs retain their executions."""
    def __init__(self, source=None, jobs=None):
        self.run = source or run()
        self.jobs = jobs or [job()]
        self.requests = []
        self.messages = [retry.ALLOCATION_FAILURE]
        self.after = "success"
        self.response = {"exit_code": 0, "response": "HTTP/2.0 201 Created", "error": ""}

    def get(self, path):
        if path == "actions/workflows/release-artifacts.yml":
            return dict(id=7, path=retry.WORKFLOW, state="active")
        if path == "actions/runs/42":
            return deepcopy(self.run)
        if path.startswith("actions/jobs/"):
            return deepcopy(next(j for j in self.jobs if str(j["id"]) == path.rsplit("/", 1)[1]))
        if path.startswith("check-runs/"):
            selected = next(j for j in self.jobs if str(j["id"]) == path.rsplit("/", 1)[1])
            return dict(id=selected["id"], app={"id": 15368, "slug": "github-actions"},
                        head_sha=self.run["head_sha"], check_suite={"id": 8},
                        name=selected["name"], conclusion=selected["conclusion"], status="completed")
        raise AssertionError(path)

    def pages(self, path, key=None):
        if path.startswith("git/matching-refs/"):
            return [{"ref": "refs/heads/main", "object": {"type": "commit", "sha": "a" * 40}}]
        if "/jobs?" in path:
            return deepcopy(self.jobs)
        if path.startswith("check-runs/"):
            return [dict(message=message, annotation_level="failure", path=".github")
                    for message in self.messages]
        raise AssertionError(path)

    def rerun(self, identifier):
        self.requests.append(identifier)
        if not self.response["exit_code"]:
            self.run["run_attempt"] += 1
            selected = next(j for j in self.jobs if j["id"] == identifier)
            selected["run_attempt"] = self.run["run_attempt"]
            selected["conclusion"] = self.after
            self.run["conclusion"] = ("success" if all(j["conclusion"] == "success" for j in self.jobs)
                                      else "failure")
        return self.response


class RetryTests(unittest.TestCase):
    def recover(self, api, source=None, pause=lambda _: None, clock=lambda: 0):
        records = []
        retry.recover(api, source or event(deepcopy(api.run)), retry.REPOSITORY,
                      records.append, pause=pause, clock=clock)
        return records

    def test_all_five_targets_and_both_recoverable_attempts(self):
        for index in range(5):
            for attempt in (1, 2):
                with self.subTest(index=index, attempt=attempt):
                    api = GitHub(run(attempt), [job(index, attempt)])
                    pauses = []
                    records = self.recover(api, pause=pauses.append)
                    self.assertEqual(api.requests, [100 + index])
                    self.assertIn(45, pauses)
                    self.assertEqual(records[-1]["decision"].split(";")[0], "No retry")
                    self.assertEqual(api.run["conclusion"], "success")

    def test_three_total_attempts(self):
        api = GitHub()
        api.after = "cancelled"
        self.recover(api)
        self.assertEqual(api.requests, [100, 100])
        self.assertEqual(api.run["run_attempt"], 3)
        self.assertEqual(api.run["conclusion"], "failure")
        api = GitHub(run(3), [job(attempt=3)])
        self.recover(api)
        self.assertEqual(api.requests, [])

    def test_success_and_real_failures_are_not_retried(self):
        for changes in (dict(conclusion="success"), dict(conclusion="failure", runner_id=12,
                          steps=[{"conclusion": "failure"}]), dict(conclusion="skipped")):
            api = GitHub(jobs=[job(**changes)])
            self.recover(api)
            self.assertEqual(api.requests, [])
        api = GitHub(run(conclusion="success"))
        self.recover(api)
        self.assertEqual(api.requests, [])

    def test_intentional_cancellation_ambiguous_and_unknown_annotation(self):
        for messages in ([], ["The operation was canceled."], [retry.ALLOCATION_FAILURE, "Build failed"]):
            api = GitHub()
            api.messages = messages
            self.recover(api)
            self.assertEqual(api.requests, [])
        api = GitHub(run(conclusion="cancelled"))
        self.recover(api)
        self.assertEqual(api.requests, [])

    def test_multiple_failures_share_budget_and_preserve_success(self):
        api = GitHub(jobs=[job(0), job(1), job(2), job(3, conclusion="success"),
                           job(4, conclusion="failure", runner_id=99)])
        self.recover(api)
        self.assertEqual(api.requests, [100, 101])
        self.assertEqual(api.jobs[2]["conclusion"], "cancelled")
        self.assertEqual(api.jobs[3]["run_attempt"], 1)
        self.assertEqual(api.jobs[4]["run_attempt"], 1)

    def test_stale_duplicate_and_active_events(self):
        for source in (run(2), run(status="in_progress")):
            api = GitHub(source)
            self.recover(api, event())
            self.assertEqual(api.requests, [])
        api = GitHub()
        original = event(deepcopy(api.run))
        self.recover(api, original)
        self.recover(api, original)
        self.assertEqual(api.requests, [100])

    def test_identity_trigger_ref_and_repository_fail_closed(self):
        for field, value in (("head_sha", "b" * 40), ("path", "publish-pypi.yml"),
                             ("workflow_id", 88), ("event", "pull_request"),
                             ("head_branch", "../../bad"), ("id", "42"),
                             ("head_repository", {"id": 123})):
            api = GitHub(run(**{field: value}))
            with self.subTest(field=field), self.assertRaises((ValueError, KeyError, AssertionError)):
                self.recover(api, event())
            self.assertEqual(api.requests, [])
        api = GitHub(run(head_branch="deleted"))
        with self.assertRaisesRegex(ValueError, "Original ref"):
            self.recover(api)
        untrusted = event()
        untrusted["repository"]["full_name"] = "attacker/fork"
        with self.assertRaisesRegex(ValueError, "Untrusted"):
            self.recover(GitHub(), untrusted)

    def test_backoff_rechecks_state(self):
        api = GitHub()
        def pause(seconds):
            if seconds == 45:
                api.run["status"] = "in_progress"
        self.recover(api, pause=pause)
        self.assertEqual(api.requests, [])

    def test_ambiguous_post_is_never_repeated(self):
        api = GitHub()
        api.response = {"exit_code": 1, "response": "", "error": "transport error"}
        with self.assertRaisesRegex(RuntimeError, "uncertain"):
            self.recover(api)
        self.assertEqual(api.requests, [100])

    def test_observation_window_does_not_cancel_or_restart_active_run(self):
        api = GitHub()
        def pause(seconds):
            if seconds == 15:
                api.run["status"] = "in_progress"
        clock = iter([0, 0, 20000])
        records = self.recover(api, pause=pause, clock=lambda: next(clock))
        self.assertIn("left untouched", records[-1]["decision"])
        self.assertEqual(api.requests, [100])

    def test_job_check_and_label_identity(self):
        for changes in (dict(labels=["self-hosted"]), dict(head_sha="b" * 40),
                        dict(run_id=55), dict(run_attempt=5), dict(name="Verify artifacts")):
            api = GitHub(jobs=[job(**changes)])
            self.recover(api)
            self.assertEqual(api.requests, [])
        api = GitHub()
        original = api.get
        def get(path):
            value = original(path)
            if path.startswith("check-runs/"):
                value["app"]["id"] = 1
            return value
        with patch.object(api, "get", get):
            self.recover(api)
        self.assertEqual(api.requests, [])

    def test_controller_rerun_does_not_repeat_uncertain_requests(self):
        with tempfile.TemporaryDirectory() as temp:
            source = Path(temp) / "event.json"
            summary = Path(temp) / "summary"
            source.write_text(json.dumps(event()))
            with patch.dict(os.environ, GITHUB_EVENT_PATH=str(source),
                            GITHUB_STEP_SUMMARY=str(summary), CONTROLLER_ATTEMPT="2"), \
                    patch.object(retry, "recover") as recover:
                retry.main()
            recover.assert_not_called()
            self.assertIn("controller reruns", summary.read_text())

    def test_tagged_push_and_annotated_tag_identity(self):
        api = GitHub(run(event="push", head_branch="v0.2.0"))
        pages = api.pages
        get = api.get
        def tag_pages(path, key=None):
            if path.startswith("git/matching-refs/"):
                return [{"ref": "refs/tags/v0.2.0", "object": {"type": "tag", "sha": "b" * 40}}]
            return pages(path, key)
        def tag_get(path):
            if path == "git/tags/" + "b" * 40:
                return {"object": {"type": "commit", "sha": "a" * 40}}
            return get(path)
        with patch.object(api, "pages", tag_pages), patch.object(api, "get", tag_get):
            self.recover(api)
        self.assertEqual(api.requests, [100])
        api = GitHub(run(event="push", head_branch="main"))
        with self.assertRaisesRegex(ValueError, "trigger"):
            self.recover(api)

    def test_allowlist_tracks_all_release_matrix_targets(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/release-artifacts.yml").read_text()
        matrix = workflow.split("        include:\n", 1)[1].split("    runs-on:", 1)[0]
        names = {}
        for entry in matrix.split("          - os: ")[1:]:
            lines = entry.splitlines()
            values = [lines[0]] + [line.split(": ", 1)[1] for line in lines[1:] if line.strip()]
            names[f"Build artifacts ({', '.join(values)})"] = values[0]
        self.assertEqual(retry.TARGETS, names)

    def test_controller_trust_and_serialization_contract(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/release-retry.yml").read_text()
        for required in ("types: [completed]", "workflows: ['Release / Build artifacts']",
                         "group: release-retry-${{ github.event.workflow_run.id }}",
                         "cancel-in-progress: false", "ref: ${{ github.sha }}",
                         "persist-credentials: false", "permissions: {}"):
            self.assertIn(required, workflow)
        for forbidden in ("workflow_dispatch:", "download-artifact", "secrets:", "head_sha }}"):
            self.assertNotIn(forbidden, workflow)
        self.assertEqual(len(re.findall(r"actions: write", workflow)), 1)

    def test_rest_pagination_and_selective_post(self):
        api = retry.API(retry.REPOSITORY)
        with patch.object(retry.subprocess, "check_output", return_value='[{"jobs": [{"id": 1}]}, {"jobs": [{"id": 2}]}]') as command:
            self.assertEqual(api.pages("actions/runs/42/jobs", "jobs"), [{"id": 1}, {"id": 2}])
            self.assertIn("--paginate", command.call_args.args[0])
        result = type("Result", (), {"returncode": 0, "stdout": "HTTP/2.0 201 Created", "stderr": ""})()
        with patch.object(retry.subprocess, "run", return_value=result) as command:
            api.rerun(100)
            self.assertEqual(command.call_args.args[0], ["gh", "api", "--include", "--method", "POST",
                             f"repos/{retry.REPOSITORY}/actions/jobs/100/rerun"])


if __name__ == "__main__":
    unittest.main()
