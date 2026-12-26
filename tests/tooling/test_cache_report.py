"""Offline cache presentation regressions; no cache service or corpus execution."""
import contextlib
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from scripts.ci import cache_report, corpus_cache


def step(outcome="success", **outputs):
    return {"outcome": outcome, "outputs": outputs}


class CacheReportTests(unittest.TestCase):
    def report(self, kind="corpus", steps=None, observations=None, directory=None):
        return cache_report.make_report(kind, "owner/project", "a" * 40, "Project",
                                        steps or {}, observations or {}, directory, 4.5)

    def test_lookup_exact_fallback_miss_and_unavailable(self):
        cases = [(step(**{"cache-hit": "true"}), "HIT"),
                 (step(**{"cache-hit": "false", "cache-matched-key": "older"}), "HIT (fallback)"),
                 (step(**{"cache-hit": "false", "cache-primary-key": "requested"}), "MISS"),
                 (step(**{"cache-primary-key": "requested"}), "MISS"),
                 (step(**{"cache-hit": "false"}), "Unavailable"),
                 (step(), "Unavailable"), ({}, "Unavailable"),
                 (step("failure", **{"cache-hit": "true"}), "Unavailable"),
                 (step("skipped"), "Unavailable"), (step("cancelled"), "Unavailable")]
        for value, expected in cases:
            with self.subTest(expected=expected, value=value):
                self.assertEqual(cache_report.lookup(value), expected)

    def test_save_does_not_claim_creation(self):
        for outcome, expected in (("success", "Completed (unconfirmed)"),
                                  ("failure", "FAILED"), ("skipped", "Skipped"),
                                  ("cancelled", "Cancelled")):
            self.assertEqual(cache_report.saved(step(outcome)), expected)
        self.assertEqual(cache_report.saved({}), "Unavailable")

    def test_corpus_hit_miss_and_invalid_recovery(self):
        for hit, validation, expected in ((True, "VALID", "HIT"),
                                           (False, "Not restored", "CREATED"),
                                           (False, "INVALID", "CREATED")):
            with self.subTest(validation=validation):
                report = self.report(steps={"restore": step(**{"cache-hit": "true" if hit else "false", "cache-primary-key": "requested"}),
                                            "prepare": step(), "save": step("skipped")},
                                     observations={"hit": hit, "validation": validation,
                                                   "bytes": 1048576, "seconds": 1.25})
                row = report["caches"][0]
                self.assertEqual(row["validation"], "VALID" if hit else
                                 "INVALID → VALID" if validation == "INVALID" else "VALID (created)")
                self.assertEqual(row["preparation"], expected)
                rendered = cache_report.render(report)
                self.assertIn("1.00 MiB (1,048,576 bytes)", rendered)
                self.assertIn("1.25 s", rendered)
                self.assertIn("a" * 40, rendered)
                self.assertIn("<details>", rendered)
                self.assertNotIn('"hit":', rendered)
                self.assertEqual(json.loads(json.dumps(report)), report)

    def test_failure_and_missing_observations_do_not_invent_measurements(self):
        for outcome in ("failure", "skipped", "cancelled", "success"):
            report = self.report(steps={"prepare": step(outcome)})
            row = report["caches"][0]
            self.assertIsNone(row["bytes"])
            self.assertIsNone(row["seconds"])
            self.assertEqual(row["validation"], "Unavailable")
            self.assertEqual(row["preparation"], "FAILED" if outcome == "failure" else "Unavailable")

    def test_base_hit_rebuild_and_failed_build(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            (directory / "pysculpt").write_bytes(b"binary")
            (directory / "identity.json").write_bytes(b"manifest")
            for hit, valid, build, expected in ((True, "true", "skipped", "HIT"),
                                               (True, "false", "success", "CREATED"),
                                               (False, "false", "success", "CREATED"),
                                               (False, "false", "failure", "FAILED")):
                with self.subTest(hit=hit, valid=valid, build=build):
                    report = self.report("base", {
                        "restore": step(**{"cache-hit": "true" if hit else "false", "cache-primary-key": "requested"}),
                        "valid": step(valid=valid), "build": step(build), "save": step(),
                        "cargo-restore": step(**{"cache-matched-key": "fallback"}),
                        "cargo-save": step()}, directory=directory)
                    base, cargo = report["caches"]
                    self.assertEqual(base["preparation"], expected)
                    self.assertEqual(base["validation"], "VALID" if valid == "true" else "INVALID" if hit else "Not restored")
                    self.assertEqual(base["bytes"], None if expected == "FAILED" else 14)
                    self.assertEqual(cargo["lookup"], "HIT (fallback)")
                    self.assertEqual(cargo["validation"], "Not performed")
                    self.assertIsNone(cargo["bytes"])
                    self.assertIsNone(cargo["seconds"])
                    self.assertIn("BASE binary", cache_report.render(report))
                    self.assertIn("Cargo dependencies", cache_report.render(report))

    def test_missing_base_files_and_steps(self):
        with tempfile.TemporaryDirectory() as temp:
            report = self.report("base", {"valid": step(valid="true")}, directory=Path(temp))
            self.assertIsNone(report["caches"][0]["bytes"])
        report = self.report("base")
        self.assertEqual(report["caches"][0]["validation"], "Unavailable")

    def test_escaping_and_unavailable_measurements(self):
        report = self.report()
        report["repository"] = "<script>|`\ntext"
        report["caches"][0]["matched_key"] = "<details>|`\r\ntext"
        markdown = cache_report.render(report)
        self.assertNotIn("<script>", markdown)
        self.assertIn("&lt;details&gt;&#124;&#96;  text", markdown)
        for value in (None, True, -1, float("nan"), float("inf"), "1"):
            self.assertEqual(cache_report.measurement(value, "bytes"), "Unavailable")
        self.assertEqual(cache_report.measurement(0, "seconds"), "0.00 s")

    def test_cli_writes_markdown_and_machine_readable_json_on_failure(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            summary = root / "summary.md"
            summary.write_text("Existing summary\n")
            env = {"REPORT_REPOSITORY": "owner/project", "REPORT_REVISION": "b" * 40,
                   "REPORT_NAME": "Fixture", "CACHE_STEPS": json.dumps({"prepare": step("failure")}),
                   "GITHUB_STEP_SUMMARY": str(summary)}
            argv = ["cache_report.py", "corpus", "--start", str(root / "missing-start"),
                    "--observations", str(root / "observations"), "--output", str(root / "report")]
            (root / "observations").write_text("{partial")
            with patch.dict(os.environ, env), patch("sys.argv", argv):
                cache_report.main()
            report = json.loads((root / "report/cache-report.json").read_text())
            self.assertIsNone(report["seconds"])
            self.assertEqual(report["revision"], "b" * 40)
            self.assertIn("FAILED", summary.read_text())
            self.assertTrue(summary.read_text().startswith("Existing summary\n"))
            self.assertTrue(summary.read_text().endswith((root / "report/cache-report.md").read_text()))

    def test_timer_and_invalid_numbers(self):
        with tempfile.TemporaryDirectory() as temp:
            start = Path(temp) / "start.json"
            with patch("sys.argv", ["cache_report.py", "start", "--start", str(start)]), \
                    patch.object(cache_report.time, "monotonic", return_value=123.5):
                cache_report.main()
            self.assertEqual(json.loads(start.read_text()), {"start": 123.5})
        report = self.report(steps={"prepare": step()}, observations={
            "hit": False, "bytes": -1, "seconds": float("inf")})
        self.assertIsNone(report["caches"][0]["bytes"])
        self.assertIsNone(report["caches"][0]["seconds"])
        json.dumps(report, allow_nan=False)

    def test_incomplete_observation_files(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "observation.json"
            self.assertEqual(cache_report.read_json(path), {})
            for content in ("", "{partial", "[]", "null", "123"):
                path.write_text(content)
                self.assertEqual(cache_report.read_json(path), {})

    def test_corpus_json_contract_and_invalid_observation(self):
        with tempfile.TemporaryDirectory() as temp:
            cache = Path(temp)
            bundle = cache / corpus_cache.hashlib.sha256(b"owner/project").hexdigest() / ("a" * 40 + ".pack")
            bundle.parent.mkdir()
            bundle.write_bytes(b"invalid")
            output = io.StringIO()
            with patch("sys.argv", ["corpus_cache.py", "owner/project", "a" * 40, temp]), \
                    patch.object(corpus_cache, "checkout", return_value=False), contextlib.redirect_stdout(output):
                corpus_cache.main()
            record = json.loads(output.getvalue())
            self.assertFalse(record["hit"])
            self.assertEqual(record["bytes"], 7)
            self.assertGreaterEqual(record["seconds"], 0)
            self.assertEqual(record["validation"], "INVALID")

    def test_workflow_reporting_and_node24_pins(self):
        root = Path(__file__).resolve().parents[2]
        for name in ("ci-corpus-cache.yml", "ci-prepare-benchmark-cache.yml", "ci-compare.yml"):
            workflow = (root / ".github/workflows" / name).read_text()
            for line in workflow.splitlines():
                if "uses: actions/cache/" in line:
                    self.assertIn("@9255dc7a253b0ccc959486e2bca901246202afeb # v5.0.1", line)
            if name != "ci-compare.yml":
                self.assertIn("CACHE_STEPS: ${{ toJSON(steps) }}", workflow)
                self.assertIn("if: always()", workflow)
                self.assertIn("name: Upload preparation report", workflow)
        corpus = (root / ".github/workflows/ci-corpus-cache.yml").read_text()
        self.assertIn("name: ${{ matrix.project.name }}", corpus)
        self.assertNotIn('corpus-cache" >> "$GITHUB_STEP_SUMMARY"', corpus)
