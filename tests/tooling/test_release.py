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

    def test_cli_commands(self):
        cases = [
            (["build", "v1.2.3"], ("gh", "workflow", "run", "release-artifacts.yml", "--ref", "v1.2.3")),
            (["runs"], ("gh", "run", "list", "--workflow", "release-artifacts.yml", "--limit", "20")),
            (["watch", "123"], ("gh", "run", "watch", "123", "--exit-status")),
            (["logs", "123"], ("gh", "run", "view", "123", "--log-failed")),
            (["view", "1.2.3"], ("gh", "release", "view", "v1.2.3")),
            (["open", "v1.2.3"], ("gh", "release", "view", "v1.2.3", "--web")),
        ]
        for args, expected in cases:
            with self.subTest(args=args), patch("sys.argv", ["release", *args]), patch.object(release, "execute") as execute:
                self.assertEqual(release.main(), 0)
                execute.assert_called_once_with(*expected)

    def test_download_isolation(self):
        good = '{"workflowName":"Prepare release artifacts","status":"completed","conclusion":"success"}'
        with tempfile.TemporaryDirectory() as temp, patch.object(release, "ROOT", Path(temp)), patch.object(release, "run", return_value=good), patch.object(release, "execute") as execute:
            release.download("123")
            execute.assert_called_once_with("gh", "run", "download", "123", "--name", "distribution", "--dir", "bundle")
            with self.assertRaises(ValueError): release.download("456")
            self.assertEqual(execute.call_count, 1)
        with tempfile.TemporaryDirectory() as temp, patch.object(release, "ROOT", Path(temp)), patch.object(release, "run", return_value='{}'), patch.object(release, "execute") as execute:
            with self.assertRaises(ValueError): release.download("123")
            self.assertFalse((Path(temp) / "bundle").exists())
            execute.assert_not_called()

    def test_finalize_confirmation(self):
        good = '{"isDraft":true,"tagName":"v1.2.3"}'
        for answer in ("no", "publish v1.2.3"):
            with patch.object(release, "run", return_value=good), patch("builtins.input", return_value=answer), patch.object(release, "execute") as execute:
                if answer == "no":
                    with self.assertRaises(ValueError): release.finalize("1.2.3")
                    execute.assert_not_called()
                else:
                    release.finalize("v1.2.3")
                    execute.assert_called_once_with("gh", "release", "edit", "v1.2.3", "--draft=false")
        with patch.object(release, "run", return_value='{"isDraft":false,"tagName":"v1.2.3"}'), patch.object(release, "execute") as execute:
            with self.assertRaises(ValueError): release.finalize("1.2.3")
            execute.assert_not_called()

    def test_failure_status(self):
        import subprocess
        with patch("sys.argv", ["release", "watch", "123"]), patch.object(release, "execute", side_effect=subprocess.CalledProcessError(7, "gh")):
            self.assertEqual(release.main(), 7)

    def test_invalid_run_ids(self):
        for value in ("0", "-1", "latest", "1;exit", ""):
            with self.assertRaises(ValueError): release.run_id(value)


if __name__ == "__main__":
    unittest.main()
