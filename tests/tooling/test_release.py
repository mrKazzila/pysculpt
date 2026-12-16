"""Release preparation and notes regression tests; never contact remotes."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from scripts.release import manage as release


class ReleaseTests(unittest.TestCase):
    def test_versions(self):
        for value in ("0.1.0", "1.2.3-rc.1", "1.2.3+build.2"):
            self.assertEqual(release.version(value), value)
        for value in ("v1.2.3", "01.2.3", "1.2", "1.2.3-01", "1.2.3;exit"):
            with self.assertRaises(ValueError): release.version(value)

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

    def test_preparation(self):
        good = ["", "main", "abc", "abc refs/heads/main", "", ""]
        with patch.object(release, "metadata"), patch.object(release, "run", side_effect=good):
            self.assertEqual(release.prepare("1.2.3"), "abc")
        for index, value in ((0, " M file"), (1, "feature"), (3, "def refs/heads/main"), (4, "v1.2.3"), (5, "abc refs/tags/v1.2.3")):
            answers = good.copy()
            answers[index] = value
            with self.subTest(index=index), patch.object(release, "metadata"), patch.object(release, "run", side_effect=answers):
                with self.assertRaises(ValueError): release.prepare("1.2.3")

    def test_confirmation_and_dispatch(self):
        with patch("sys.argv", ["release", "tag", "1.2.3"]), patch.object(release, "prepare", return_value="abc"), patch("builtins.input", return_value="no"), patch.object(release, "run") as run:
            self.assertEqual(release.main(), 1)
            run.assert_not_called()
        with patch("sys.argv", ["release", "publish", "1.2.3", "123"]), patch.object(release, "run") as run:
            self.assertEqual(release.main(), 0)
            run.assert_called_once_with("gh", "workflow", "run", "publish-pypi.yml", "--ref", "v1.2.3", "-f", "build_run=123")


if __name__ == "__main__":
    unittest.main()
