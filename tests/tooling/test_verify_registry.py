"""Offline publication verification fixtures and trust-boundary checks."""
from contextlib import contextmanager
import hashlib
import io
import json
import os
from pathlib import Path
import signal
import tempfile
import unittest
from unittest.mock import patch
from urllib.error import HTTPError, URLError

from scripts.release.testpypi import approve
from scripts.verification import registry, verify_python, verify_registry
from scripts.verification.verify_distribution import PLATFORMS, VERSION, artifact_names

SOURCE = "a" * 40
REF = f"refs/tags/v{VERSION}"
PAYLOAD = b"approved wheel fixture"
HASH = hashlib.sha256(PAYLOAD).hexdigest()


class Fixture:
    def __init__(self):
        self.approval = {"version": VERSION, "files": {
            Path(artifact_names(target)[1]).name: HASH for target in PLATFORMS
        }}
        self.release = {"info": {"name": "pysculpt", "version": VERSION}, "urls": []}
        self.simple = {"name": "pysculpt", "files": [
            {"filename": "pysculpt-0.0.1-py3-none-any.whl"}
        ]}
        for name in self.approval["files"]:
            url = f"https://{registry.PYPI.file_host}/packages/xx/yy/{name}"
            row = {"filename": name, "url": url, "yanked": False}
            self.release["urls"].append({**row, "digests": {"sha256": HASH}, "packagetype": "bdist_wheel"})
            self.simple["files"].append({**row, "hashes": {"sha256": HASH}})
        self.report = {"attempts": []}
        self.body = PAYLOAD
        self.failures = []

    def request(self, url, accept):
        if self.failures:
            raise self.failures.pop(0)
        if url.endswith("/json"):
            return io.BytesIO(json.dumps(self.release).encode())
        if url.endswith("/simple/pysculpt/"):
            assert accept == "application/vnd.pypi.simple.v1+json"
            return io.BytesIO(json.dumps(self.simple).encode())
        assert url in {row["url"] for row in self.release["urls"]}
        return io.BytesIO(self.body)

    def verify(self, *, attempts=1, pause=lambda _: None):
        with tempfile.TemporaryDirectory() as temp, patch.object(registry, "request", self.request):
            registry.wait_for_inventory(registry.PYPI, self.approval, Path(temp), self.report,
                                        attempts=attempts, pause=pause)

    def bundle(self, directory):
        (directory / "SOURCE").write_text(f"{SOURCE}\n{REF}\n")
        (directory / "python").mkdir()
        for name in self.approval["files"]:
            (directory / "python" / name).write_bytes(PAYLOAD)
        (directory / "SHA256SUMS").write_text("".join(
            f"{HASH}  python/{name}\n" for name in self.approval["files"]))
        approve(directory)


@contextmanager
def publisher_env(**overrides):
    defaults = dict(GITHUB_SHA=SOURCE, GITHUB_REF=REF, RUN_ID="11", GITHUB_RUN_ID="22",
                    GITHUB_RUN_ATTEMPT="1", APPROVED_ARTIFACT="33", UV_SETUP="success")
    with patch.dict(os.environ, defaults | overrides):
        yield


class RegistryVerificationTests(unittest.TestCase):
    def test_exact_five_wheels_from_both_apis(self):
        fixture = Fixture()
        fixture.verify()
        report = fixture.report
        self.assertEqual(len(report["json_files"]), 5)
        self.assertCountEqual(report["simple_files"], fixture.approval["files"])
        self.assertEqual(report["byte_checksums"], fixture.approval["files"])
        self.assertTrue(report["advertised_checksums"])

    def test_negative_inventory_at_either_api(self):
        for endpoint in ("release", "simple"):
            for fault, reason in (("missing", "Missing"), ("unexpected", "Unexpected"),
                                  ("yanked", "Yanked"), ("duplicate", "duplicate"),
                                  ("hash", "Advertised"), ("name", "package"),
                                  ("type", "type"), ("version", "version")):
                if endpoint == "simple" and fault in {"type", "version"}:
                    continue
                with self.subTest(endpoint=endpoint, fault=fault):
                    fixture = Fixture()
                    data = getattr(fixture, endpoint)
                    files = data["urls" if endpoint == "release" else "files"]
                    row = files[-1]
                    if fault == "missing":
                        files.pop()
                    elif fault == "unexpected":
                        row["filename"] = f"pysculpt-{VERSION}.tar.gz"
                    elif fault == "yanked":
                        row["yanked"] = True if endpoint == "release" else ""
                    elif fault == "duplicate":
                        files.append(dict(row))
                    elif fault == "hash":
                        row["digests" if endpoint == "release" else "hashes"]["sha256"] = "0" * 64
                    elif fault == "type":
                        row["packagetype"] = "sdist"
                    elif fault == "version":
                        data["info"]["version"] = "0.0.1"
                    else:
                        data.get("info", data)["name"] = "other"
                    with self.assertRaisesRegex(registry.RegistryError, reason):
                        fixture.verify()
                    self.assertFalse(fixture.report["byte_checksums"])

    def test_bytes_must_match_and_download_size_is_bounded(self):
        fixture = Fixture()
        fixture.body = b"different"
        with self.assertRaisesRegex(registry.RegistryError, "Downloaded SHA256"):
            fixture.verify()
        with patch.object(registry, "WHEEL_LIMIT", 4):
            with self.assertRaisesRegex(registry.RegistryError, "exceeds"):
                fixture.verify()
        with patch.object(registry, "METADATA_LIMIT", 4):
            with self.assertRaisesRegex(registry.RegistryError, "metadata exceeds"):
                fixture.verify()
        with patch.object(registry, "request", return_value=io.BytesIO(b"null")):
            with self.assertRaisesRegex(registry.RegistryError, "JSON object"):
                registry.fetch_release(registry.PYPI, VERSION)

    @unittest.skipUnless(hasattr(signal, "SIGALRM"), "Registry verifier runs on Linux")
    def test_malformed_artifact_identity_fails_before_network_or_installation(self):
        fixture = Fixture()
        with tempfile.TemporaryDirectory() as temp, publisher_env():
            bundle = Path(temp)
            fixture.bundle(bundle)
            for value in (None, "", " ", "0", "-1", "+1", "01", "1\n", "1,2", "1x", "1.0", "1e2", "１",
                          "9007199254740992", "9007199254740993"):
                with self.subTest(value=value), patch.dict(os.environ), \
                        patch.object(registry, "request") as request, \
                        patch.object(verify_registry, "install_matrix") as install:
                    if value is None:
                        os.environ.pop("APPROVED_ARTIFACT", None)
                    else:
                        os.environ["APPROVED_ARTIFACT"] = value
                    report = {}
                    verify_registry.verify(registry.PYPI, bundle, report, seconds=100, pythons=("3.12",))
                    self.assertEqual(report["status"], "failed")
                    self.assertIn("artifact ID", report["failure_reason"])
                    self.assertIsNone(report["artifact_id"])
                    request.assert_not_called()
                    install.assert_not_called()

    def test_untrusted_or_mismatched_download_urls_are_rejected(self):
        for change in (
                lambda url: url.replace("https:", "http:"),
                lambda url: url.replace("files.pythonhosted.org", "test-files.pythonhosted.org"),
                lambda url: url.replace("files.pythonhosted.org", "files.pythonhosted.org.invalid"),
                lambda url: url.replace("https://", "https://user:secret@"),
                lambda url: url.replace("files.pythonhosted.org", "files.pythonhosted.org:444"),
                lambda url: url + "?token=secret",
                lambda url: url + "/wrong.whl"):
            fixture = Fixture()
            row = fixture.simple["files"][-1]
            row["url"] = change(row["url"])
            with self.subTest(change=row["url"]), self.assertRaisesRegex(registry.RegistryError, "Untrusted"):
                fixture.verify()
            self.assertNotIn("secret", json.dumps(fixture.report))

    def test_redirect_is_rejected_before_another_request(self):
        response = io.BytesIO()
        with self.assertRaisesRegex(registry.RegistryError, "redirect rejected"):
            registry.NoRedirects().redirect_request(
                None, response, 302, "", {}, "https://example.invalid/injected.whl")
        self.assertTrue(response.closed)

    def test_retries_propagation_and_transient_errors(self):
        fixture = Fixture()
        fixture.failures = [HTTPError("ignored", 503, "", {}, io.BytesIO()), URLError("temporary")]
        wheel = fixture.simple["files"].pop()
        pauses = []

        def propagate(seconds):
            pauses.append(seconds)
            if len(pauses) == 3:
                fixture.simple["files"].append(wheel)

        fixture.verify(attempts=4, pause=propagate)
        self.assertEqual(pauses, [15, 15, 15])
        self.assertEqual(len(fixture.report["attempts"]), 4)
        self.assertEqual(fixture.report["attempts"][-1]["status"], "Verified")

    def test_only_real_404_proves_absence_for_reconciliation(self):
        with patch.object(registry, "request", side_effect=HTTPError("ignored", 404, "", {}, io.BytesIO())):
            self.assertIsNone(registry.fetch_release(registry.TEST_PYPI, VERSION))
        with patch.object(registry, "request", side_effect=HTTPError("ignored", 403, "", {}, io.BytesIO())):
            with self.assertRaises(HTTPError):
                registry.fetch_release(registry.TEST_PYPI, VERSION)

    def test_nontransient_http_error_fails_without_retry(self):
        fixture = Fixture()
        fixture.failures = [HTTPError("secret", 403, "", {}, io.BytesIO())]
        with self.assertRaisesRegex(registry.RegistryError, "HTTP 403"):
            fixture.verify(attempts=12, pause=lambda _: self.fail("unexpected retry"))
        self.assertNotIn("secret", json.dumps(fixture.report))

    @unittest.skipUnless(hasattr(signal, "SIGALRM"), "Registry verifier runs on Linux")
    def test_overall_deadline_interrupts_active_verification_and_is_reported(self):
        fixture = Fixture()
        with tempfile.TemporaryDirectory() as temp, publisher_env():
            bundle = Path(temp)
            fixture.bundle(bundle)
            # Deliver the real alarm signal without depending on wall clock timing.
            def expire(*args):
                signal.raise_signal(signal.SIGALRM)
            report = {}
            with patch.object(verify_registry, "detect_target", return_value=verify_registry.LINUX_TARGET), \
                    patch.object(registry, "request", side_effect=expire):
                verify_registry.verify(registry.PYPI, bundle, report, seconds=100, pythons=("3.12",))
            self.assertIn("deadline exceeded", report["failure_reason"])
            self.assertEqual(report["status"], "failed")
            self.assertIn("Published, verification failed.", verify_registry.summary(report))

    @unittest.skipUnless(hasattr(signal, "SIGALRM"), "Registry verifier runs on Linux")
    def test_retry_uses_the_same_approval_in_a_later_attempt(self):
        fixture = Fixture()
        with tempfile.TemporaryDirectory() as temp, publisher_env():
            bundle = Path(temp)
            fixture.bundle(bundle)
            self.assertEqual(json.loads((bundle / "approval.json").read_text())["publisher_run"], "22")
            for overrides in ({"GITHUB_RUN_ATTEMPT": "2"}, {"RUN_ID": "other"},
                              {"GITHUB_RUN_ID": "other"}, {"GITHUB_SHA": "other"}, {"GITHUB_REF": "other"}):
                calls = []
                def install(requested, directory, source, version, *, checks):
                    self.assertEqual(source.read_bytes(), PAYLOAD)
                    self.assertEqual(source.name, Path(artifact_names(verify_registry.LINUX_TARGET)[1]).name)
                    calls.append(requested)
                    checks["cli_smoke"] = "PASS"
                report = {}
                with self.subTest(overrides=overrides), publisher_env(**overrides), \
                        patch.object(verify_registry, "detect_target", return_value=verify_registry.LINUX_TARGET), \
                        patch.object(registry, "request", fixture.request), \
                        patch.object(verify_registry, "verify_install", install):
                    verify_registry.verify(registry.PYPI, bundle, report, seconds=100, pythons=verify_python.PYTHONS)
                if "GITHUB_RUN_ATTEMPT" in overrides:
                    self.assertEqual(report["status"], "passed")
                    self.assertEqual(report["artifact_id"], "33")
                    self.assertEqual(calls, list(verify_python.PYTHONS))
                    self.assertEqual(report["source"], [SOURCE, REF])
                else:
                    self.assertIn("artifact unavailable or invalid", report["failure_reason"])
                    self.assertEqual(calls, [])
            (bundle / "approval.json").unlink()
            report = {}
            verify_registry.verify(registry.PYPI, bundle, report, seconds=100, pythons=verify_python.PYTHONS)
            self.assertIn("artifact unavailable", report["failure_reason"])

    @unittest.skipUnless(hasattr(signal, "SIGALRM"), "Registry verifier runs on Linux")
    def test_failed_byte_verification_writes_reports_without_installing(self):
        fixture = Fixture()
        fixture.body = b"wrong bytes"
        with tempfile.TemporaryDirectory() as temp, publisher_env():
            root = Path(temp)
            fixture.bundle(root)
            output, summary = root / "report.json", root / "summary.md"
            with patch.dict(os.environ, GITHUB_STEP_SUMMARY=str(summary)), \
                    patch("sys.argv", ["verify_registry", "pypi", "--bundle", temp, "--report", str(output)]), \
                    patch.object(verify_registry, "detect_target", return_value=verify_registry.LINUX_TARGET), \
                    patch.object(registry, "request", fixture.request), \
                    patch.object(verify_registry, "install_matrix") as install, patch("builtins.print"):
                self.assertEqual(verify_registry.main(), 1)
            install.assert_not_called()
            self.assertIn("Downloaded SHA256 mismatch", json.loads(output.read_text())["failure_reason"])
            self.assertIn("Published, verification failed.", summary.read_text())

    def test_matrix_checks_metadata_and_cli_before_marking_success(self):
        for fault in ("name", "version", "cli", None):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                scripts = root / "Python 3.12" / ("Scripts" if os.name == "nt" else "bin")
                scripts.mkdir(parents=True)
                (scripts / ("pysculpt.exe" if os.name == "nt" else "pysculpt")).touch()
                metadata = dict(name="pysculpt", version=VERSION, path=str(scripts.parent))
                if fault in metadata:
                    metadata[fault] = "incorrect"
                cli_version = "pysculpt wrong" if fault == "cli" else f"pysculpt {VERSION}"
                rows = []
                with patch.object(verify_python, "command", return_value=json.dumps(metadata)) as command, \
                        patch.object(verify_python, "verify_interpreter"), \
                        patch("subprocess.check_output", side_effect=[cli_version, "check"]) as invoke, \
                        patch("scripts.verification.verify_distribution.run"):
                    if fault:
                        with self.assertRaisesRegex(registry.RegistryError, "CLI checks failed"):
                            verify_registry.install_matrix(root / "wheel.whl", VERSION, root, ["3.12"], rows)
                    else:
                        verify_registry.install_matrix(root / "wheel.whl", VERSION, root, ["3.12"], rows)
                install = command.call_args_list[1].args
                self.assertIn("--no-index", install)
                self.assertIn("--no-deps", install)
                self.assertNotIn("--default-index", install)
                self.assertEqual(rows[0]["status"], "FAILED" if fault else "PASS")
                if fault in {"name", "version"}:
                    invoke.assert_not_called()


if __name__ == "__main__":
    unittest.main()
