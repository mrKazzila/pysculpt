"""Exercise coverage reporting without an LLVM toolchain."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from scripts.ci.coverage_profiles import generate
from scripts.ci.coverage_summary import render


class CoverageSummaryTests(unittest.TestCase):
    def test_summary_uses_measured_totals_and_marks_missing_metrics(self):
        report = {"data": [{"totals": {
            "lines": {"count": 10, "covered": 9},
            "regions": {"count": 8, "covered": 5},
            "branches": {"count": 0, "covered": 0},
        }}]}
        summary = render(report)
        self.assertIn("| Lines | 9 | 1 | 10 | 90.00% |", summary)
        self.assertIn("| Regions | 5 | 3 | 8 | 62.50% |", summary)
        self.assertIn("| Branches | — | — | — | Unavailable |", summary)
        self.assertIn("| Functions | — | — | — | Unavailable |", summary)


def llvm_profdata():
    if tool := os.environ.get("LLVM_PROFDATA"):
        return shutil.which(tool)
    if shutil.which("rustc"):
        result = subprocess.run(["rustc", "--print", "target-libdir"],
                                capture_output=True, text=True, check=False)
        if result.returncode == 0:
            return shutil.which(Path(result.stdout.strip()).parent / "bin" / "llvm-profdata")
    return None


class ProfileIntegrityTests(unittest.TestCase):
    def test_unexpected_corruption_fails_without_publishing_coverage(self):
        profdata = llvm_profdata()
        if not profdata:
            self.skipTest("requires the optional Rust LLVM tools component")
        for corrupt in (b"", b"\x81", b"malformed LLVM raw profile"):
            with self.subTest(corrupt=corrupt), tempfile.TemporaryDirectory() as directory:
                build = Path(directory)
                raw, excluded, report = (build / name for name in ("raw", "expected-loss", "report"))
                raw.mkdir()
                excluded.mkdir()
                (raw / "valid.profraw").write_text("sample\n# Func Hash:\n123\n"
                                                   "# Num Counters:\n1\n# Counter Values:\n7\n")
                ordinary_bad = raw / "unexpected.profraw"
                ordinary_bad.write_bytes(corrupt)
                (excluded / "init-fsize.profraw").write_bytes(b"\x81")
                with patch("sys.stderr") as stderr:
                    self.assertEqual(generate(profdata, build, build / "pysculpt", report), 1)
                self.assertIn("unexpected.profraw", "".join(call.args[0]
                                                            for call in stderr.write.call_args_list))
                health = json.loads((report / "profile-health.json").read_text())
                self.assertEqual(health["measurement_status"], "FAILED")
                self.assertEqual(health["profiles_discovered"], 3)
                self.assertEqual(health["profiles_merged"], 0)
                self.assertEqual(health["expected_excluded_profiles"], 1)
                self.assertEqual(health["unexpected_invalid_profiles"], 1)
                self.assertEqual(health["invalid_profile_paths"], [str(ordinary_bad)])
                self.assertIn("Measurement status **FAILED**", (report / "summary.md").read_text())
                self.assertFalse((report / "coverage.json").exists())
                self.assertFalse((report / "lcov.info").exists())
                self.assertFalse((report / "html").exists())
