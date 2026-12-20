"""Regression tests for release metadata and notes."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from scripts.release import manage as release


class ReleaseTests(unittest.TestCase):
    def test_versions(self):
        for value in ("0.1.0", "1.2.3-rc.1", "1.2.3+build.2"):
            self.assertEqual(release.version(value), value)
        for value in ("01.2.3", "1.2", "1.2.3-01", "1.2.3;exit"):
            with self.assertRaises(ValueError): release.version(value)

    def test_version_prefix(self):
        self.assertEqual(release.version("v1.2.3"), "1.2.3")

    def test_changelog(self):
        text = "## Unreleased\nfuture\n## 1.2.3 — 2026-12-16\n- change\n### Fixes\n- fix\n## 1.2.2\nold"
        self.assertEqual(release.changelog(text, "1.2.3"), "- change\n### Fixes\n- fix")
        for text in ("## 1.2.3 — Unreleased\n- item", "## 1.2.3\n", "## 1.2.30\n- item", "## 1.2.3\na\n## 1.2.3\nb"):
            with self.assertRaises(ValueError): release.changelog(text, "1.2.3")

    def test_metadata(self):
        with tempfile.TemporaryDirectory() as temp, patch.object(release, "ROOT", Path(temp)):
            root = Path(temp)
            (root / "Cargo.toml").write_text('[package]\nversion="1.2.3"')
            (root / "Cargo.lock").write_text('[[package]]\nname="pysculpt"\nversion="1.2.3"')
            (root / "CHANGELOG.md").write_text('## 1.2.3 — 2026-12-16\n- change')
            self.assertEqual(release.metadata("1.2.3"), "- change")
            self.assertIn("pysculpt==1.2.3", release.notes("1.2.3"))
            (root / "Cargo.lock").write_text('[[package]]\nname="pysculpt"\nversion="1.2.2"')
            with self.assertRaises(ValueError): release.metadata("1.2.3")


if __name__ == "__main__":
    unittest.main()
