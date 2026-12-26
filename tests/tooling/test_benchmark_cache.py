"""Offline corpus-cache regression tests."""
import tempfile
from pathlib import Path
import unittest
from unittest.mock import patch
from scripts.ci import corpus_cache


class CorpusTests(unittest.TestCase):
    def test_missing_and_corrupt_cache_fetch_exact_revision(self):
        for corrupt in (False, True):
            with tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                cache = root / "cache"
                calls = []
                def git(path, *args):
                    calls.append(args)
                    if args[:2] == ("rev-parse", "HEAD"):
                        return b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n"
                    return b""
                with patch.object(corpus_cache, "git", git):
                    self.assertFalse(corpus_cache.checkout(
                        "owner/repo", "a" * 40, root / "checkout", cache))
                self.assertIn(("fetch", "--quiet", "--depth=1",
                               "https://github.com/owner/repo.git", "a" * 40), calls)


class BinaryTests(unittest.TestCase):
    def test_exact_identity_and_corruption(self):
        import hashlib
        import json
        from scripts.ci.build_cache import valid, digest
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            identity = {"revision": "a", "rustc": "1", "flags": ""}
            (root / "pysculpt").write_bytes(b"binary")
            (root / "identity.json").write_text(json.dumps({
                "identity": identity, "sha256": hashlib.sha256(b"binary").hexdigest()}))
            self.assertTrue(valid(root, identity))
            for key in identity:
                changed = dict(identity, **{key: "different"})
                self.assertFalse(valid(root, changed))
                self.assertNotEqual(digest(identity), digest(changed))
            (root / "pysculpt").write_bytes(b"corrupt")
            self.assertFalse(valid(root, identity))


class ScopeTests(unittest.TestCase):
    def test_conservative_skip_and_force(self):
        from scripts.ci.comparison_scope import eligible
        self.assertTrue(eligible([b"README.md", b"docs/guide.md"]))
        for path in (b"src/lib.rs", b"Cargo.lock", b"scripts/ci/compare.py", b"unknown", b"docs/config.json"):
            self.assertFalse(eligible([b"README.md", path]))
        self.assertFalse(eligible([b"README.md"], True))
        self.assertFalse(eligible([]))


class ErrorTests(unittest.TestCase):
    def test_multiset_errors(self):
        from scripts.ci.compare import error_comparison
        error = {"path": "a.py", "message": "old", "line": 1}
        changed = dict(error, message="new")
        result = error_comparison([error, error], [error, changed])
        self.assertEqual(result["unchanged"], 1)
        self.assertEqual(result["changed"][0]["count"], 1)
        self.assertEqual(error_comparison([], []) ["base"], 0)
        self.assertEqual(len(error_comparison([], [error])["added"]), 1)
        self.assertEqual(len(error_comparison([error], [])["removed"]), 1)
