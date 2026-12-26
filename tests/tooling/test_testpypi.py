"""Mocked registry, artifact and installer regression tests; never publishes."""
from copy import deepcopy
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest
from unittest.mock import patch
from urllib.error import HTTPError

from scripts.release import testpypi as staging

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ["a" * 40, f"refs/tags/v{staging.VERSION}"]


def manifest():
    return {"version": staging.VERSION, "source": SOURCE,
            "files": {Path(staging.artifact_names(target)[1]).name: "a" * 64
                      for target in staging.PLATFORMS}}


def registry(approval=None):
    approval = approval or manifest()
    return {"info": {"name": "pysculpt", "version": approval["version"]},
            "urls": [{"filename": name, "digests": {"sha256": checksum},
                      "yanked": False, "packagetype": "bdist_wheel"}
                     for name, checksum in approval["files"].items()]}


def production_allowed(verify="success", toggle="true", publish="success",
                       staging_verify="success", cancelled=False):
    # Evaluate the actual workflow expression over the scenario matrix, rather
    # than duplicating the dependency policy in a separate implementation.
    workflow = (ROOT / ".github/workflows/publish-pypi.yml").read_text()
    expression = workflow.split("  publish:\n", 1)[1].split("    if: >-\n", 1)[1].split("    runs-on:", 1)[0]
    values = {"needs.verify.result": verify, "needs.verify.outputs.testpypi": toggle,
              "needs.testpypi.result": publish, "needs.verify_testpypi.result": staging_verify}
    expression = re.sub(r"needs\.[\w.]+", lambda match: repr(values[match[0]]), expression)
    expression = expression.replace("!cancelled()", str(not cancelled))
    expression = expression.replace("&&", " and ").replace("||", " or ")
    return eval(" ".join(expression.split()), {"__builtins__": {}}, {})


class StagingTests(unittest.TestCase):
    def test_feature_configuration(self):
        for value, expected in (("", False), ("false", False), ("true", True)):
            self.assertEqual(staging.enabled(value), expected)
        for value in ("TRUE", "False", "1", "yes", " true "):
            with self.assertRaisesRegex(ValueError, "TEST_PYPI_ENABLED"):
                staging.enabled(value)
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / "output"
            with patch.dict(os.environ, {"GITHUB_OUTPUT": str(output)}, clear=True), \
                    patch("sys.argv", ["testpypi", "toggle"]):
                staging.main()
            self.assertEqual(output.read_text(), "testpypi=false\n")

    def test_matching_partial_missing_and_conflicting_inventory(self):
        approval = manifest()
        self.assertEqual(staging.missing(approval, registry()), [])
        self.assertEqual(staging.missing(approval, None), sorted(approval["files"]))
        partial = registry()
        first = partial["urls"].pop(0)["filename"]
        self.assertEqual(staging.missing(approval, partial), [first])
        for change in ("hash", "unexpected", "duplicate", "version", "name", "yanked", "type"):
            data = registry()
            if change == "hash": data["urls"][0]["digests"]["sha256"] = "b" * 64
            elif change == "unexpected": data["urls"][0]["filename"] = "unexpected.whl"
            elif change == "duplicate": data["urls"].append(deepcopy(data["urls"][0]))
            elif change == "version": data["info"]["version"] = "9.9.9"
            elif change == "name": data["info"]["name"] = "other"
            elif change == "yanked": data["urls"][0]["yanked"] = True
            else: data["urls"][0]["packagetype"] = "sdist"
            with self.subTest(change=change), self.assertRaises(ValueError):
                staging.missing(approval, data)

    def test_propagation_is_bounded_and_conflicts_fail_immediately(self):
        pause = []
        partial = registry()
        partial["urls"].pop()
        with patch.object(staging, "fetch", side_effect=[None, partial, registry()]), \
                patch.object(staging, "verify_available") as available:
            staging.wait_for_inventory(manifest(), pause=pause.append)
            available.assert_called_once()
        self.assertEqual(pause, [15, 15])
        with patch.object(staging, "fetch", return_value=None):
            with self.assertRaisesRegex(ValueError, "propagation"):
                staging.wait_for_inventory(manifest(), attempts=2, pause=lambda _: None)
        conflict = registry()
        conflict["urls"][0]["digests"]["sha256"] = "bad"
        with patch.object(staging, "fetch", return_value=conflict) as fetch:
            with self.assertRaisesRegex(ValueError, "Conflicting"):
                staging.wait_for_inventory(manifest(), pause=lambda _: self.fail("must not wait"))
            self.assertEqual(fetch.call_count, 1)

    def test_registry_404_differs_from_authentication_and_server_errors(self):
        for code in (404, 403, 500):
            with patch.object(staging, "urlopen", side_effect=HTTPError("url", code, "error", {}, io.BytesIO())):
                if code == 404:
                    self.assertIsNone(staging.fetch(staging.VERSION))
                else:
                    with self.assertRaises(HTTPError): staging.fetch(staging.VERSION)
        with patch.object(staging, "fetch", side_effect=[HTTPError("url", 503, "", {}, io.BytesIO()), registry()]), \
                patch.object(staging, "verify_available"):
            staging.wait_for_inventory(manifest(), pause=lambda _: None)
        with patch.object(staging, "fetch", side_effect=HTTPError("url", 403, "", {}, io.BytesIO())):
            with self.assertRaises(HTTPError):
                staging.wait_for_inventory(manifest(), pause=lambda _: self.fail("must not wait"))

    def test_remote_wheel_availability_bytes_and_host(self):
        approval = manifest()
        data = registry()
        for file in data["urls"]:
            file["url"] = "https://test-files.pythonhosted.org/packages/" + file["filename"]
            approval["files"][file["filename"]] = hashlib.sha256(b"remote wheel").hexdigest()
        def response(url, **kwargs):
            result = io.BytesIO(b"remote wheel")
            result.url = url
            return result
        with patch.object(staging, "urlopen", side_effect=response) as fetch:
            staging.verify_available(approval, data)
            self.assertEqual(fetch.call_count, 5)
        with patch.object(staging, "urlopen", side_effect=response):
            approval["files"][data["urls"][0]["filename"]] = "bad"
            with self.assertRaisesRegex(ValueError, "bytes conflict"):
                staging.verify_available(approval, data)
        data["urls"][0]["url"] = "https://unrelated.invalid/wheel"
        with patch.object(staging, "urlopen") as fetch:
            with self.assertRaisesRegex(ValueError, "host"):
                staging.verify_available(approval, data)
            fetch.assert_not_called()

    def bundle(self, root):
        approval = manifest()
        (root / "python").mkdir()
        for name in approval["files"]:
            path = root / "python" / name
            path.write_bytes(b"approved fixture " + name.encode())
            approval["files"][name] = staging.digest(path)
        (root / "approval.json").write_text(json.dumps(approval))
        return approval

    def environment(self):
        return patch.dict(os.environ, GITHUB_SHA=SOURCE[0], GITHUB_REF=SOURCE[1])

    def test_approval_is_derived_from_original_source_and_checksums(self):
        with tempfile.TemporaryDirectory() as temp, self.environment():
            root = Path(temp)
            approval = self.bundle(root)
            (root / "approval.json").unlink()
            (root / "SOURCE").write_text("\n".join(SOURCE) + "\n")
            (root / "SHA256SUMS").write_text("".join(
                f"{checksum}  python/{name}\n" for name, checksum in approval["files"].items()))
            self.assertEqual(staging.approve(root), approval)

    def test_reconciliation_copies_only_missing_bytes_and_accepts_complete(self):
        for count in (0, 2, 5):
            with self.subTest(count=count), tempfile.TemporaryDirectory() as temp, self.environment():
                root = Path(temp)
                approval = self.bundle(root)
                data = registry(approval)
                data["urls"] = data["urls"][:count]
                destination = root / "upload"
                with patch.object(staging, "fetch", return_value=data):
                    self.assertEqual(staging.prepare(root, destination), count < 5)
                self.assertEqual({p.name for p in destination.iterdir()},
                                 set(approval["files"]) - {f["filename"] for f in data["urls"]})
                for path in destination.iterdir():
                    self.assertEqual(staging.digest(path), approval["files"][path.name])

    def test_approved_artifact_identity_and_contents(self):
        for fault in ("missing", "extra", "hash", "source", "version", "symlink"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as temp, self.environment():
                root = Path(temp)
                approval = self.bundle(root)
                wheel = next((root / "python").iterdir())
                if fault == "missing": wheel.unlink()
                elif fault == "extra": (root / "python/extra").write_text("")
                elif fault == "hash": wheel.write_text("corrupt")
                elif fault == "symlink":
                    wheel.unlink()
                    wheel.symlink_to(root / "approval.json")
                else:
                    approval[fault] = "wrong"
                    (root / "approval.json").write_text(json.dumps(approval))
                with self.assertRaises(ValueError): staging.approved(root)

    def test_simple_index_download_is_hash_checked_before_execution(self):
        for fault in (None, "hash", "version"):
            approval = manifest()
            commands = []
            pauses = []
            def command(*args):
                commands.append(tuple(str(arg) for arg in args))
                if "download" in args:
                    # The mocked index is initially behind the JSON API.
                    if sum("download" in call for call in commands) == 1:
                        raise subprocess.CalledProcessError(1, args)
                    directory = Path(args[args.index("--dest") + 1])
                    name = next(iter(approval["files"]))
                    path = directory / name
                    path.write_bytes(b"downloaded")
                    approval["files"][name] = "bad" if fault == "hash" else staging.digest(path)
                return "wrong" if fault == "version" else staging.VERSION
            with self.subTest(fault=fault), patch.object(staging, "command", command), \
                    patch.object(staging, "verify_smoke") as verify:
                if fault:
                    with self.assertRaises(ValueError): staging.smoke(approval, pause=pauses.append)
                    verify.assert_not_called()
                else:
                    staging.smoke(approval, pause=pauses.append)
                    verify.assert_called_once()
                self.assertEqual(pauses, [15])
                download = next(call for call in commands if "download" in call)
                for option in (staging.INDEX, "--no-deps", "--only-binary=:all:", "--no-cache-dir"):
                    self.assertIn(option, download)
                if fault == "hash": self.assertFalse(any("install" in call for call in commands))

    def test_pip_environment_has_no_extra_index_or_user_configuration(self):
        with patch.dict(os.environ, PIP_EXTRA_INDEX_URL="https://unrelated.invalid/", PYTHONPATH="bad"), \
                patch.object(staging.subprocess, "check_output", return_value="ok") as execute:
            staging.command("python", "--version")
        env = execute.call_args.kwargs["env"]
        self.assertNotIn("PIP_EXTRA_INDEX_URL", env)
        self.assertNotIn("PYTHONPATH", env)
        self.assertEqual(env["PIP_CONFIG_FILE"], os.devnull)

    def test_production_gate_matrix(self):
        self.assertTrue(production_allowed(toggle="false", publish="skipped", staging_verify="skipped"))
        self.assertTrue(production_allowed())
        for status in ("failure", "cancelled", "skipped", ""):
            self.assertFalse(production_allowed(publish=status))
            self.assertFalse(production_allowed(staging_verify=status))
            self.assertFalse(production_allowed(verify=status))
            self.assertFalse(production_allowed(verify=status, toggle="false", publish="skipped", staging_verify="skipped"))
        for toggle in ("", "invalid"):
            self.assertFalse(production_allowed(toggle=toggle))
        self.assertFalse(production_allowed(cancelled=True))

    def test_workflow_retains_security_and_exact_artifact_paths(self):
        workflow = (ROOT / ".github/workflows/publish-pypi.yml").read_text()
        self.assertIn("workflow_dispatch:", workflow)
        self.assertNotIn("skip-existing", workflow)
        self.assertIn("environment: pypi", workflow)
        self.assertIn("environment: testpypi", workflow)
        self.assertIn("repository-url: https://test.pypi.org/legacy/", workflow)
        self.assertEqual(workflow.count("name: ${{ needs.verify.outputs.artifact }}"), 3)
        self.assertIn("needs: publish", workflow)
        production = workflow.split("  publish:\n", 1)[1].split("  github_release:", 1)[0]
        self.assertIn("packages-dir: bundle/python/", production)
        self.assertIn("scripts.release.testpypi check", production)


if __name__ == "__main__":
    unittest.main()
