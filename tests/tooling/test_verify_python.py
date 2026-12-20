"""Offline tests of Python compatibility isolation and failure reporting."""
import io
import json
from pathlib import Path
import unittest
from contextlib import redirect_stdout
from unittest.mock import patch

from scripts.verification import verify_python as verify


class PythonCompatibilityTests(unittest.TestCase):
    def test_interpreter_substitution_is_rejected(self):
        probe = json.dumps({"version": [3, 12], "prefix": "/tmp/env", "base": "/base"})
        with patch.object(verify, "command", return_value=probe):
            with self.assertRaisesRegex(ValueError, "substitution"):
                verify.verify_interpreter(Path("/tmp/env/bin/python"), "3.9", Path("/tmp/env"))

    def test_nonisolated_interpreter_is_rejected(self):
        probe = json.dumps({"version": [3, 9], "prefix": "/base", "base": "/base"})
        with patch.object(verify, "command", return_value=probe):
            with self.assertRaisesRegex(ValueError, "isolated"):
                verify.verify_interpreter(Path("/base/bin/python"), "3.9", Path("/tmp/env"))

    def test_matrix_continues_after_failure_and_unsupported_environment(self):
        output = io.StringIO()
        outcomes = [RuntimeError("installation failed"), verify.UnsupportedEnvironment("unavailable"), None]
        with patch.object(verify, "PYTHONS", ("3.9", "3.10", "3.11")), patch.object(
            verify, "verify_install", side_effect=outcomes
        ) as install, redirect_stdout(output):
            self.assertEqual(verify.verify_matrix("pysculpt==0.1.0", "0.1.0", True), 1)
        self.assertEqual(install.call_count, 3)
        self.assertIn('"status": "FAIL"', output.getvalue())
        self.assertIn('"status": "UNSUPPORTED"', output.getvalue())
        self.assertIn('"status": "PASS"', output.getvalue())

    def test_missing_managed_download_is_unsupported_but_network_failure_is_not(self):
        for message, expected in [("No download found for request", verify.UnsupportedEnvironment),
                                  ("Failed to download: connection refused", RuntimeError)]:
            with self.subTest(message=message), patch.object(verify, "command", side_effect=RuntimeError(message)):
                with self.assertRaises(expected):
                    verify.verify_install("3.15", Path("/tmp/example"), Path("wheel.whl"), "0.1.0")

    def test_pypi_requires_an_exact_version(self):
        for version in ("latest", ">=0.1", "0.1.*", "0.1.0 --index other"):
            with self.subTest(version=version), patch("sys.argv", ["verify", "--pypi", version]):
                with redirect_stdout(io.StringIO()), patch("sys.stderr", new_callable=io.StringIO):
                    with self.assertRaises(SystemExit) as error:
                        verify.main()
                self.assertEqual(error.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
