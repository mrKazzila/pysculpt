"""Mocked staging reconciliation and production gate tests; never publishes."""
from copy import deepcopy
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from scripts.release import testpypi as staging
from scripts.verification.registry import TEST_PYPI, release_files

ROOT = Path(__file__).resolve().parents[2]
IDENTITY = {"build_run": "123", "publisher_run": "456"}
SOURCE = ["a" * 40, f"refs/tags/v{staging.VERSION}"]


def manifest():
    return {"version": staging.VERSION, "source": SOURCE, **IDENTITY,
            "files": {Path(staging.artifact_names(target)[1]).name: "a" * 64
                      for target in staging.PLATFORMS}}


def registry(approval=None):
    approval = approval or manifest()
    return {"info": {"name": "pysculpt", "version": approval["version"]},
            "urls": [{"filename": name, "digests": {"sha256": checksum},
                      "yanked": False, "packagetype": "bdist_wheel",
                      "url": f"https://{TEST_PYPI.file_host}/packages/{name}"}
                     for name, checksum in approval["files"].items()]}


def production_allowed(verify="success", publish="success",
                       staging_verify="success", cancelled=False):
    # Evaluate the actual workflow expression over the scenario matrix, rather
    # than duplicating the dependency policy in a separate implementation.
    workflow = (ROOT / ".github/workflows/publish-pypi.yml").read_text()
    expression = workflow.split("  publish:\n", 1)[1].split("    if: >-\n", 1)[1].split("    runs-on:", 1)[0]
    values = {"needs.verify.result": verify,
              "needs.testpypi.result": publish, "needs.verify_testpypi.result": staging_verify}
    expression = re.sub(r"needs\.[\w.]+", lambda match: repr(values[match[0]]), expression)
    expression = expression.strip().removeprefix("${{").removesuffix("}}")
    expression = expression.replace("!cancelled()", str(not cancelled))
    expression = expression.replace("&&", " and ").replace("||", " or ")
    return eval(" ".join(expression.split()), {"__builtins__": {}}, {})


class StagingTests(unittest.TestCase):
    def test_matching_partial_missing_and_conflicting_inventory(self):
        approval = manifest()
        self.assertEqual(set(release_files(TEST_PYPI, approval, registry())), set(approval["files"]))
        self.assertEqual(release_files(TEST_PYPI, approval, None), {})
        partial = registry()
        first = partial["urls"].pop(0)["filename"]
        self.assertEqual(approval["files"].keys() - release_files(TEST_PYPI, approval, partial).keys(), {first})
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
                release_files(TEST_PYPI, approval, data)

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
        return patch.dict(os.environ, GITHUB_SHA=SOURCE[0], GITHUB_REF=SOURCE[1],
                          RUN_ID=IDENTITY["build_run"], GITHUB_RUN_ID=IDENTITY["publisher_run"])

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
                with patch.object(staging, "fetch_release", return_value=data):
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

    def test_production_gate_matrix(self):
        self.assertTrue(production_allowed())
        for status in ("failure", "cancelled", "skipped", ""):
            self.assertFalse(production_allowed(publish=status))
            self.assertFalse(production_allowed(staging_verify=status))
            self.assertFalse(production_allowed(verify=status))
        self.assertFalse(production_allowed(cancelled=True))

    def test_missing_or_obsolete_setting_cannot_bypass_staging(self):
        workflow = (ROOT / ".github/workflows/publish-pypi.yml").read_text()
        self.assertNotIn("TEST_PYPI_ENABLED", workflow)
        staging_publish = workflow.split("  testpypi:\n", 1)[1].split("  verify_testpypi:", 1)[0]
        self.assertIn("    needs: verify", staging_publish)
        self.assertNotIn("\n    if:", staging_publish)
        self.assertIn("if: steps.reconcile.outputs.upload == 'true'", staging_publish)
        self.assertIn("needs: [verify, testpypi]", workflow)
        self.assertIn("needs: [verify, testpypi, verify_testpypi]", workflow)

    def test_every_approval_download_requires_validated_identity(self):
        workflow = (ROOT / ".github/workflows/publish-pypi.yml").read_text()
        guards = re.findall(
            r"      - name: Validate approved artifact ID\n"
            r"        run: ([^\n]+)\n"
            r"      - name: Download approved wheels\n"
            r"        uses: actions/download-artifact@[^\n]+\n"
            r"        with:\n          artifact-ids: \$\{\{ env.APPROVED_ARTIFACT \}\}", workflow)
        self.assertEqual(len(guards), workflow.count("uses: actions/download-artifact@"))
        self.assertEqual(len(guards), 4)
        self.assertEqual(set(guards), {"python3 -B -m scripts.release.testpypi validate-artifact-id"})
        valid_ids = {"1", "123456789012345", "9007199254740991"}
        for value in (None, "", " ", "0", "-1", "+1", "01", " 1", "1 ", "1\n",
                      "1,2", "1x", "1.0", "1e2", "１", "9007199254740992", "9007199254740993",
                      *sorted(valid_ids)):
            with self.subTest(value=value):
                env = os.environ.copy()
                env.pop("APPROVED_ARTIFACT", None)
                if value is not None:
                    env["APPROVED_ARTIFACT"] = value
                command = [sys.executable, *guards[0].split()[1:]]
                result = subprocess.run(command, cwd=ROOT, env=env, capture_output=True)
                self.assertEqual(result.returncode == 0, value in valid_ids)

    @unittest.skipUnless(shutil.which("bash"), "Workflow shell requires bash")
    def test_reconciliation_output_gate_fails_closed_even_with_matching_registry(self):
        workflow = (ROOT / ".github/workflows/publish-pypi.yml").read_text()
        gate = re.search(
            r"      - name: Validate reconciliation output\n"
            r"        env:\n          UPLOAD_REQUIRED: \$\{\{ steps.reconcile.outputs.upload \}\}\n"
            r"        run: \|\n((?: {10}[^\n]*\n)+)"
            r"      - name: Publish missing packages\n"
            r"        if: steps.reconcile.outputs.upload == 'true'\n", workflow)
        self.assertIsNotNone(gate)
        self.assertEqual(len(release_files(TEST_PYPI, manifest(), registry())), 5)
        for value in (None, "", " ", "TRUE", "False", "true ", " false", "true\n",
                      "true,false", "0", "yes", "true", "false"):
            with self.subTest(value=value):
                env = os.environ.copy()
                env.pop("UPLOAD_REQUIRED", None)
                if value is not None:
                    env["UPLOAD_REQUIRED"] = value
                guard = subprocess.run(["bash", "-e", "-c", gate[1]], env=env, capture_output=True)
                valid = value in {"true", "false"}
                self.assertEqual(guard.returncode == 0, valid)
                upload = guard.returncode == 0 and value == "true"
                self.assertEqual(upload, value == "true")
                # Even granting a successful staging verification, the production
                # expression must block when reconciliation failed.
                self.assertEqual(production_allowed(publish="success" if guard.returncode == 0 else "failure"),
                                 valid)

    def test_verification_and_draft_require_success_with_read_only_verifiers(self):
        workflow = (ROOT / ".github/workflows/publish-pypi.yml").read_text()
        sections = re.split(r"^  ([a-z_]+):\n", workflow.split("\njobs:\n")[1], flags=re.MULTILINE)
        jobs = dict(zip(sections[1::2], sections[2::2]))
        for job, needs in (("verify_testpypi", "[verify, testpypi]"), ("verify_pypi", "publish"),
                           ("github_release", "verify_pypi")):
            with self.subTest(job=job):
                self.assertIn(f"    needs: {needs}\n", jobs[job])
                # GitHub's default success() condition applies to the dependency.
                self.assertNotIn("\n    if:", jobs[job])
        for job in ("verify_testpypi", "verify_pypi"):
            with self.subTest(job=job):
                verifier = jobs[job]
                self.assertIn("    permissions:\n      actions: read\n      contents: read\n    env:", verifier)
                for forbidden in ("environment:", "id-token:", "secrets.", "gh-action-pypi-publish", "password:"):
                    self.assertNotIn(forbidden, verifier)
                self.assertIn("retention-days: 30", verifier)
        self.assertIn("steps.approval.outputs.artifact-id", jobs["verify"])
        self.assertIn("APPROVED_ARTIFACT: ${{ needs.verify.outputs.artifact }}", jobs["publish"])
        self.assertIn("artifact: ${{ needs.verify.outputs.artifact }}", jobs["publish"])
        self.assertIn("APPROVED_ARTIFACT: ${{ needs.publish.outputs.artifact }}", jobs["verify_pypi"])
        self.assertIn("artifact-ids: ${{ env.APPROVED_ARTIFACT }}", jobs["verify_pypi"])
        self.assertIn("run-id: ${{ github.run_id }}", jobs["verify_pypi"])
        self.assertNotIn("github.run_attempt", jobs["verify_pypi"].split("- name: Upload verification report")[0])

    def test_workflow_retains_security_and_exact_artifact_paths(self):
        workflow = (ROOT / ".github/workflows/publish-pypi.yml").read_text()
        self.assertIn("workflow_dispatch:", workflow)
        self.assertNotIn("skip-existing", workflow)
        self.assertIn("environment: pypi", workflow)
        self.assertIn("environment: testpypi", workflow)
        self.assertIn("repository-url: https://test.pypi.org/legacy/", workflow)
        self.assertEqual(workflow.count("artifact-ids: ${{ env.APPROVED_ARTIFACT }}"), 4)
        self.assertIn("needs: publish", workflow)
        production = workflow.split("  publish:\n", 1)[1].split("  verify_pypi:", 1)[0]
        self.assertIn("packages-dir: bundle/python/", production)
        self.assertIn("scripts.release.testpypi check", production)


if __name__ == "__main__":
    unittest.main()
