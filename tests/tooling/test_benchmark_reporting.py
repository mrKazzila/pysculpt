"""Presentation contracts shared by job summaries, artifacts and comments."""

from copy import deepcopy
import json
from pathlib import Path
import unittest

from scripts.ci import compare, publish_comparison as publisher

FIXTURE = Path(__file__).with_name("fixtures") / "publication" / "v2-completed.json"


class ReportingTests(unittest.TestCase):
    def setUp(self):
        self.report = json.loads(FIXTURE.read_text())
        self.item = self.report["projects"][0]

    def outputs(self):
        return (publisher.render(self.report, 13, "owner/repo"),
                compare.markdown([self.item], [self.item], self.report))

    def test_instruction_counters_stay_null(self):
        before = deepcopy(self.report)
        for body in self.outputs():
            self.assertIn("N/A", body)
            self.assertIn("GitHub-hosted runners", body)
            self.assertNotIn("+0.00%", body)
            self.assertIn("informational", body)
            self.assertIn("actions/runs/13", body)
        self.assertEqual(self.report, before)

    def test_diagnostic_difference_matrix(self):
        for differences in ([0, 0, 0, 8], [1, 0, 0, 8], [0, 1, 0, 8], [0, 0, 1, 8]):
            self.item["diagnostics"] = differences
            for body in self.outputs():
                expected = "Diagnostics changed" if any(differences[:3]) else "No diagnostic changes"
                self.assertIn(expected, body)
                if any(differences[:3]):
                    self.assertNotIn("No diagnostic changes", body)

    def test_identical_diagnostics_and_existing_errors(self):
        for total in (0, 2):
            self.item["processing_error_counts"] = dict(base=total, head=total, unchanged=total,
                                                       added=0, removed=0, changed=0)
            self.item["statuses"] = ["unchanged_errors"] if total else []
            self.item["processing_error_examples"] = []
            for body in self.outputs():
                self.assertIn("No diagnostic changes" + (" · 2 existing errors" if total else ""), body)

    def test_new_and_resolved_errors(self):
        for status, old, new, label in (("new_errors", 0, 1, "New processing errors"),
                                       ("errors_resolved", 1, 0, "Processing errors resolved")):
            self.item["statuses"] = [status]
            self.item["processing_error_counts"] = dict(base=old, head=new, unchanged=0,
                                                       added=new, removed=old, changed=0)
            for body in self.outputs():
                self.assertIn(label, body)
                self.assertIn(f"BASE {old} / HEAD {new}", body)

    def test_simultaneous_failures_survive(self):
        self.item["diagnostics"] = [1, 2, 3, 0]
        self.item["statuses"] += ["timeout", "crash", "unstable_output", "workload_changed"]
        for body in self.outputs():
            for label in ("Diagnostics changed", "Timeout", "Crash", "Unstable output",
                          "Workload changed", "Processing errors changed"):
                self.assertIn(label, body)
            self.assertNotIn("No diagnostic changes", body)

    def test_locations_and_escaping(self):
        example = self.item["processing_error_examples"][0]
        example.update(path="[x](https://evil)/<img>|`@user.py", message="</details>\n# @user [link](url)",
                       line=None, column=None)
        for body in self.outputs():
            self.assertIn("Structured location unavailable", body)
            for raw in ("<img>", "# @user", "[link](url)", "[x](https://evil)"):
                self.assertNotIn(raw, body)
            self.assertEqual(body.count("<details>"), 1)
            self.assertEqual(body.count("</details>"), 1)
        example.update(path=None, line=4, column=None)
        for body in self.outputs():
            self.assertIn("Path unavailable", body)
            self.assertIn("line 4, column unavailable", body)

    def test_mixed_samples_do_not_invent_transitions(self):
        self.item["processing_error_counts"] = dict(base=2, head=2, unchanged=1,
                                                   added=0, removed=0, changed=1)
        for body in self.outputs():
            self.assertIn("Transition unavailable in publication sample", body)
            self.assertIn("Existing: 1", body)
            self.assertIn("Changed: 1", body)

    def test_examples_are_bounded(self):
        self.item["processing_error_examples"] *= 2
        with self.assertRaises(ValueError):
            publisher.render(self.report, 13, "owner/repo")
        self.item["processing_error_examples"] = self.item["processing_error_examples"][:3]
        self.assertLess(len(publisher.render(self.report, 13, "owner/repo")), 60000)
        self.report["projects"] = [deepcopy(self.item) for _ in range(30)]
        for item in self.report["projects"]:
            for example in item["processing_error_examples"]:
                example.update(path="<" * 160, message="<" * 160, kind="<" * 160)
        with self.assertRaisesRegex(ValueError, "rendering limit"):
            publisher.render(self.report, 13, "owner/repo")

        with self.assertRaisesRegex(ValueError, "rendering limit"):
            compare.markdown(self.report["projects"], self.report["projects"], self.report)

    def test_full_report_labels_transitions(self):
        old, new = self.item["processing_error_examples"]
        project = dict(self.item, runs={"base": {"processing_errors": [old]},
                                       "head": {"processing_errors": [new]}})
        project["processing_error_comparison"] = compare.error_comparison([old], [new])
        body = compare.markdown([project], [self.item], self.report)
        self.assertIn("Changed &#40;BASE&#41;", body)
        self.assertIn("Changed &#40;HEAD&#41;", body)
