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
