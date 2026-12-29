"""Exercise coverage reporting without an LLVM toolchain."""
import unittest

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
