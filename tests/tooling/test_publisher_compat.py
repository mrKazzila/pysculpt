"""Wire fixtures from both real producer entry points, independent of new producer code."""

from copy import deepcopy
import hashlib
import io
import json
from pathlib import Path
import unittest
from unittest.mock import patch
import zipfile

from scripts.ci import publish_comparison as publisher

FIXTURES = Path(__file__).with_name("fixtures") / "publication"


def fixture(name):
    return json.loads((FIXTURES / name).read_text())


class CompatibilityTests(unittest.TestCase):
    def test_wire_versions_render(self):
        for name, expected in (("v1-completed.json", "Processing errors"),
                               ("v2-completed.json", "Processing errors changed"),
                               ("v2-skipped.json", "Intentionally skipped")):
            with self.subTest(name=name):
                body = publisher.render(fixture(name), 13, "owner/repo")
                self.assertIn(expected, body)
                self.assertTrue(body.startswith(publisher.MARKER))
                self.assertIn("/actions/runs/13", body)
        self.assertIn("Checked files Δ", publisher.render(fixture("v1-completed.json"), 13, "owner/repo"))
        self.assertIn("Failed files BASE / HEAD", publisher.render(fixture("v2-completed.json"), 13, "owner/repo"))

    def test_malformed_envelopes_rejected(self):
        for name in ("v1-completed.json", "v2-completed.json", "v2-skipped.json"):
            for key, value in (("schema_version", True), ("schema_version", 3),
                               ("schema_version", "2"), ("run_id", False),
                               ("head_sha", "invalid"), ("unknown", "extra"),
                               ("projects", {})):
                report = fixture(name)
                report[key] = value
                with self.subTest(name=name, key=key, value=value), self.assertRaises((ValueError, KeyError, TypeError)):
                    publisher.render(report, 13, "owner/repo")
            for key in fixture(name):
                report = fixture(name)
                del report[key]
                with self.subTest(name=name, missing=key), self.assertRaises((ValueError, KeyError, TypeError)):
                    publisher.render(report, 13, "owner/repo")

    def test_versions_do_not_accept_each_others_records(self):
        report = fixture("v1-completed.json")
        report["projects"][0]["statuses"] = ["changed_errors"]
        with self.assertRaises(ValueError):
            publisher.render(report, 13, "owner/repo")
        report = fixture("v2-skipped.json")
        for key, value in (("reason", "unknown"), ("outcome", "unknown"), ("projects", [{}])):
            with self.subTest(key=key), self.assertRaises(ValueError):
                publisher.render(dict(report, **{key: value}), 13, "owner/repo")

    def test_malformed_v2_project_data_rejected(self):
        original = fixture("v2-completed.json")
        cases = [("statuses", ["unknown"]), ("statuses", ["processing_error"]),
                 ("statuses", []), ("statuses", [{}]),
                 ("failed_files", [0]), ("failed_files", [-1, 0]),
                 ("failed_files", [True, 1]), ("processing_error_counts", None),
                 ("processing_error_counts", {"base": 1}),
                 ("processing_error_examples", [{}]),
                 ("delta_percent", dict.fromkeys(publisher.PERCENT_KEYS, 1))]
        for key, value in cases:
            report = deepcopy(original)
            report["projects"][0][key] = value
            with self.subTest(key=key, value=value), self.assertRaises((ValueError, TypeError)):
                publisher.render(report, 13, "owner/repo")
        for field in ("base", "head", "unchanged", "added", "removed", "changed"):
            report = deepcopy(original)
            report["projects"][0]["processing_error_counts"][field] = -1
            with self.subTest(field=field), self.assertRaises(ValueError):
                publisher.render(report, 13, "owner/repo")

    def test_v2_completed_error_status_matrix(self):
        cases = [("No diagnostic changes", dict(base=0, head=0, unchanged=0, added=0, removed=0, changed=0)),
                 ("unchanged_errors", dict(base=1, head=1, unchanged=1, added=0, removed=0, changed=0)),
                 ("new_errors", dict(base=0, head=1, unchanged=0, added=1, removed=0, changed=0)),
                 ("errors_resolved", dict(base=1, head=0, unchanged=0, added=0, removed=1, changed=0)),
                 ("changed_errors", dict(base=1, head=1, unchanged=0, added=1, removed=1, changed=0))]
        for status, counts in cases:
            report = fixture("v2-completed.json")
            project = report["projects"][0]
            project["statuses"] = [] if status == "No diagnostic changes" else [status]
            project["processing_error_counts"] = counts
            project["failed_files"] = [counts["base"], counts["head"]]
            project["processing_error_examples"] = []
            with self.subTest(status=status):
                self.assertIn(("existing errors" if status == "unchanged_errors" else publisher.STATUS_LABELS.get(status, status)), publisher.render(report, 13, "owner/repo"))

    def test_examples_are_escaped_and_null_metrics_remain_unavailable(self):
        report = fixture("v2-completed.json")
        report["projects"][0]["processing_error_examples"][0]["message"] = "</code><script>|`\n@user"
        body = publisher.render(report, 13, "owner/repo")
        self.assertNotIn("<script>", body)
        self.assertIn("&#60;script&#62;", body)
        self.assertIn("Unavailable", body)
        self.assertNotIn("+0.00%", body)

    def test_full_artifact_and_identity_pipeline_for_each_version(self):
        run = {"id": 13, "run_attempt": 2, "workflow_id": 41, "repository": {"id": 99},
               "path": ".github/workflows/ci-compare.yml", "event": "pull_request",
               "status": "completed", "conclusion": "success", "head_sha": "b" * 40,
               "head_branch": "patch", "head_repository": {"id": 10}, "pull_requests": [], "run_number": 13}
        pull = {"number": 43, "state": "open", "head": {"ref": "patch", "sha": "b" * 40, "repo": {"id": 10}},
                "base": {"ref": "main", "sha": "a" * 40, "repo": {"id": 99}}}
        event = {"action": "completed", "workflow_run": run, "repository": {"id": 99, "full_name": "owner/repo"}}
        for name in ("v1-completed.json", "v2-completed.json", "v2-skipped.json"):
            stream = io.BytesIO()
            with zipfile.ZipFile(stream, "w") as archive:
                archive.writestr("publication.json", (FIXTURES / name).read_bytes())
            content = stream.getvalue()
            artifact = {"name": "comparison-publication-13-2", "id": 24, "expired": False,
                        "size_in_bytes": len(content), "digest": "sha256:" + hashlib.sha256(content).hexdigest()}
            root = "repos/owner/repo"
            responses = {f"{root}/actions/runs/13": run,
                         f"{root}/actions/workflows/ci-compare.yml": {"id": 41},
                         f"{root}/actions/runs/13/artifacts?name=comparison-publication-13-2&per_page=100": {"total_count": 1, "artifacts": [artifact]},
                         f"{root}/pulls/43": pull, f"{root}/issues/43/comments": [[]]}
            writes = []
            def request(endpoint, *options, data=None):
                if data is not None:
                    writes.append(data)
                    return b"{}"
                if endpoint.endswith("/artifacts/24/zip"):
                    return content
                return json.dumps(responses[endpoint]).encode()
            with self.subTest(name=name), patch.object(publisher, "gh", request):
                publisher.publish(event, "owner/repo")
                self.assertEqual(len(writes), 1)
                artifact["digest"] = "sha256:" + "0" * 64
                with self.assertRaises(ValueError):
                    publisher.publish(event, "owner/repo")
                self.assertEqual(len(writes), 1)
                artifact["digest"] = "sha256:" + hashlib.sha256(content).hexdigest()
                for key, value in (("run_attempt", 1), ("workflow_id", 42), ("head_sha", "c" * 40)):
                    responses[f"{root}/actions/runs/13"] = dict(run, **{key: value})
                    with self.assertRaises(ValueError):
                        publisher.publish(event, "owner/repo")
                    self.assertEqual(len(writes), 1)
                responses[f"{root}/actions/runs/13"] = run
                responses[f"{root}/pulls/43"] = dict(pull, state="closed")
                with self.assertRaises(ValueError):
                    publisher.publish(event, "owner/repo")
                self.assertEqual(len(writes), 1)
