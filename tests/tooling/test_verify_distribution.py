"""Offline regression tests for release bundle verification."""
import io
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

from scripts.verification import verify_distribution as verify


class VerificationTests(unittest.TestCase):
    def test_platforms(self):
        cases = [("Darwin", "arm64", "aarch64-apple-darwin"),
                 ("Darwin", "x86_64", "x86_64-apple-darwin"),
                 ("Linux", "aarch64", "aarch64-unknown-linux-gnu"),
                 ("Linux", "x86_64", "x86_64-unknown-linux-gnu"),
                 ("Windows", "AMD64", "x86_64-pc-windows-msvc")]
        for system, machine, target in cases:
            with self.subTest(target=target), patch.object(verify.platform, "system", return_value=system), patch.object(verify.platform, "machine", return_value=machine):
                self.assertEqual(verify.detect_target(), target)
                archive, wheel = verify.artifact_names(target)
                self.assertIn(target, archive)
                self.assertEqual(wheel, f"python/pysculpt-{verify.VERSION}-py3-none-{verify.PLATFORMS[target]}.whl")

    def test_unsupported(self):
        for system, machine in [("FreeBSD", "amd64"), ("Windows", "arm64"), ("Linux", "riscv64")]:
            with patch.object(verify.platform, "system", return_value=system), patch.object(verify.platform, "machine", return_value=machine):
                with self.assertRaisesRegex(ValueError, "Unsupported"):
                    verify.detect_target()

    def bundle(self, root):
        for target in verify.PLATFORMS:
            archive, wheel = verify.artifact_names(target)
            for name in (archive, wheel):
                path = root / name
                path.parent.mkdir(exist_ok=True)
                path.write_bytes(b"fixture")
            (root / (archive + ".sha256")).write_text(f"{verify.digest(root / archive)}  {Path(archive).name}\n")
        (root / "SOURCE").write_text("a" * 40 + f"\nrefs/tags/v{verify.VERSION}\n")
        self.manifest(root)

    def manifest(self, root):
        names = sorted(p for p in root.rglob("*") if p.is_file() and p.name != "SHA256SUMS")
        (root / "SHA256SUMS").write_text("".join(f"{verify.digest(p)}  {p.relative_to(root).as_posix()}\n" for p in names))

    def test_bundle_failures(self):
        for fault in ("corrupt", "missing", "unexpected", "duplicate", "malformed", "traversal", "source"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                self.bundle(root)
                artifact = root / verify.artifact_names(next(iter(verify.PLATFORMS)))[1]
                manifest = root / "SHA256SUMS"
                if fault == "corrupt": artifact.write_bytes(b"corrupt")
                elif fault == "missing": artifact.unlink()
                elif fault == "unexpected": (root / "extra").write_text("")
                elif fault == "duplicate": manifest.write_text(manifest.read_text() * 2)
                elif fault == "malformed": manifest.write_text("bad manifest")
                elif fault == "traversal": manifest.write_text("0" * 64 + "  ../outside\n")
                else:
                    (root / "SOURCE").write_text("bad source")
                    self.manifest(root)
                with self.assertRaises(ValueError): verify.verify_bundle(root)

    def test_valid_bundle_and_tag_mismatch(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            self.bundle(root)
            cargo = f'[package]\nversion = "{verify.VERSION}"'
            with patch.object(verify, "run"), patch.object(verify.subprocess, "check_output", side_effect=[cargo, "a" * 40]):
                verify.verify_bundle(root)
            with patch.object(verify, "run"), patch.object(verify.subprocess, "check_output", side_effect=[cargo, "b" * 40]):
                with self.assertRaisesRegex(ValueError, "local tag"): verify.verify_bundle(root)

    def test_incompatible_target(self):
        output = io.StringIO()
        with patch.object(verify, "detect_target", return_value="aarch64-apple-darwin"), patch("sys.argv", ["verify", "x86_64-apple-darwin"]), redirect_stdout(output):
            self.assertEqual(verify.main(), 1)
        self.assertIn("Explicit target x86_64-apple-darwin is incompatible with aarch64-apple-darwin", output.getvalue())


if __name__ == "__main__":
    unittest.main()
