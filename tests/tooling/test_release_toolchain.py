"""Regression coverage for the independent release compiler policy."""

import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class ReleaseToolchainTests(unittest.TestCase):
    @unittest.skipUnless(shutil.which("bash"), "requires Bash")
    def test_release_compiler_is_independent_of_msrv(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "Cargo.toml").write_text('[package]\nrust-version = "9.99"\n')
            commands = root / "bin"
            commands.mkdir()
            log = root / "commands"
            for name in ("rustup", "rustc", "python", "cargo", "maturin"):
                stub = commands / name
                stub.write_text('#!/bin/bash\nprintf "%s %s %s\\n" "${0##*/}" "$*" "${RUSTUP_TOOLCHAIN:-}" >> "$COMMAND_LOG"\n')
                stub.chmod(0o755)
            subprocess.run(["bash", str(ROOT / "scripts/build/build_release_target.sh"),
                            "aarch64-apple-darwin"], cwd=root, check=True,
                           env={**os.environ, "PATH": str(commands) + os.pathsep + os.environ["PATH"],
                                "COMMAND_LOG": str(log), "RUSTUP_TOOLCHAIN": "stable"})
            lines = log.read_text().splitlines()
            self.assertIn("rustup toolchain install 1.98.0 --profile minimal --target aarch64-apple-darwin stable", lines)
            for line in lines[1:]:
                self.assertTrue(line.endswith(" 1.98.0"), line)
            self.assertNotIn("msrv.py", log.read_text())
        manylinux = (ROOT / "scripts/build/build_manylinux.sh").read_text()
        self.assertIn('bash scripts/build/build_release_target.sh "$TARGET"', manylinux)
