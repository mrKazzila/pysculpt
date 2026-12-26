"""Offline corpus-cache regression tests."""
import os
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
            (root / "pysculpt").chmod(0o755)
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
        for path in (b"src/lib.rs", b"Cargo.lock", b"scripts/ci/compare.py", b"unknown", b"docs/config.json", b"docs/explanations/PSC001.md", b"docs/references/STYLEGUIDE.md"):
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


class RealGitTests(unittest.TestCase):
    # Hooks export repository-local Git variables; fixtures must use their own repos.
    @patch.dict(os.environ, {k: v for k, v in os.environ.items()
                             if not k.startswith("GIT_")}, clear=True)
    def test_roundtrip_corruption_and_revision(self):
        import subprocess
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source"
            source.mkdir()
            def run(*args):
                return subprocess.check_output(["git", "-c", "core.hooksPath=/dev/null", "-C", str(source), *args])
            run("init", "-q")
            (source / "x.py").write_text("pass\n")
            run("add", ".")
            tree = run("write-tree").decode().strip()
            first = run("-c", "user.name=Test", "-c", "user.email=test@example.com", "commit-tree", tree, "-m", "fixture").decode().strip()
            second = run("-c", "user.name=Test", "-c", "user.email=test@example.com", "commit-tree", tree, "-p", first, "-m", "second").decode().strip()
            run("update-ref", "refs/heads/main", second)
            run("symbolic-ref", "HEAD", "refs/heads/main")
            revision = run("rev-parse", "HEAD").decode().strip()
            real_git = corpus_cache.git
            def local_git(path, *args):
                return real_git(path, *(str(source) if arg == "https://github.com/test/repo.git" else arg for arg in args))
            with patch.object(corpus_cache, "git", local_git):
                self.assertFalse(corpus_cache.checkout("test/repo", revision, root / "first", root / "cache"))
                self.assertTrue(corpus_cache.checkout("test/repo", revision, root / "second", root / "cache"))
                self.assertEqual((root / "second" / "x.py").read_text(), "pass\n")
                pack = next((root / "cache").rglob("*.pack"))
                pack.write_bytes(b"corrupt")
                self.assertFalse(corpus_cache.checkout("test/repo", revision, root / "third", root / "cache"))
                previous = run("rev-parse", "HEAD^").decode().strip()
                self.assertFalse(corpus_cache.checkout("test/repo", previous, root / "fourth", root / "cache"))


class PublicationTests(unittest.TestCase):
    def test_skip_is_distinct_and_bounded(self):
        from scripts.ci.publish_comparison import render
        report = {"schema_version": 2, "outcome": "skipped", "reason": "documentation_only", "projects": [],
                  "base_sha": "a" * 40, "head_sha": "b" * 40, "pr": 1, "run_id": 1, "attempt": 1}
        self.assertIn("Intentionally skipped", render(report, 1, "owner/repo"))
        for field, value in (("reason", "unknown"), ("projects", [{}]), ("schema_version", 1)):
            with self.assertRaises(ValueError):
                render(dict(report, **{field: value}), 1, "owner/repo")

    def test_error_status_combinations_and_workload(self):
        from scripts.ci import compare
        from scripts.ci.publish_comparison import render
        from collections import Counter
        error = {"path": "a", "kind": "parse", "message": "old", "line": 1, "column": None}
        other = dict(error, path="b")
        cases = [([], [], []), ([error], [error], ["unchanged_errors"]),
                 ([], [error], ["new_errors"]), ([error], [], ["errors_resolved"]),
                 ([error], [other], ["changed_errors"]),
                 ([error], [dict(error, message="new")], ["changed_errors"])]
        for old, new, expected in cases:
            project = {"name": "Fixture", "revision": "a" * 40, "runs": {},
                       "diagnostics": {"added": [], "removed": [], "unchanged": 0, "changed_rules": []},
                       "file_count_delta": dict.fromkeys(compare.COUNTERS[:3], 0)}
            for role, errors in (("base", old), ("head", new)):
                project["runs"][role] = {"processing_errors": errors, "issues": [],
                    "counts": {"failed_files": len(errors)},
                    "samples": dict.fromkeys(compare.MEASURES, 1),
                    "cold": [{"status": "processing_error" if errors else "ok"}],
                    "warm": [{"status": "processing_error" if errors else "ok"}]}
            summary = compare.publication(project)
            self.assertEqual(summary["statuses"], expected)
            report = {"schema_version": 2, "outcome": "completed",
                      "base_sha": "a" * 40, "head_sha": "b" * 40,
                      "pr": 1, "run_id": 1, "attempt": 1, "projects": [summary]}
            self.assertIn("Fixture", render(report, 1, "owner/repo"))
            if old != new:
                self.assertIsNone(summary["delta_percent"]["warm_seconds"])
            project["file_count_delta"]["discovered_files"] = 1
            self.assertIn("workload_changed", compare.publication(project)["statuses"])

    def test_workflow_trust_contracts(self):
        root = Path(__file__).resolve().parents[2]
        pr = (root / ".github/workflows/ci-compare.yml").read_text()
        trusted = (root / ".github/workflows/ci-prepare-benchmark-cache.yml").read_text()
        corpus = (root / ".github/workflows/ci-corpus-cache.yml").read_text()
        self.assertNotIn("actions/cache/save@", pr)
        self.assertIn("github.ref == 'refs/heads/main'", trusted)
        self.assertIn("github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main'", corpus)
        self.assertNotIn("pull_request_target", pr + trusted + corpus)
        self.assertIn("cargo +stable build --locked --release", trusted)


class IdentityTests(unittest.TestCase):
    def test_build_inputs_invalidate_identity(self):
        import os
        from scripts.ci.build_cache import identity, digest
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory)
            (source / "Cargo.lock").write_text("one")
            with patch("subprocess.check_output", return_value="rustc host: x86_64-unknown-linux-gnu"), patch.dict(os.environ, {"ImageVersion": "one", "RUSTFLAGS": ""}):
                original = identity(source, "a" * 40)
                with patch.dict(os.environ, {"CARGO_REGISTRIES_CRATES_IO_TOKEN": "secret"}):
                    self.assertEqual(original, identity(source, "a" * 40))
                self.assertNotEqual(digest(original), digest(identity(source, "b" * 40)))
                (source / "Cargo.lock").write_text("two")
                self.assertNotEqual(digest(original), digest(identity(source, "a" * 40)))
                (source / "Cargo.lock").write_text("one")
                for name in ("ImageVersion", "RUSTFLAGS", "CARGO_BUILD_TARGET"):
                    with patch.dict(os.environ, {name: "changed"}):
                        self.assertNotEqual(digest(original), digest(identity(source, "a" * 40)))
                with patch("subprocess.check_output", return_value="different compiler"):
                    self.assertNotEqual(digest(original), digest(identity(source, "a" * 40)))
