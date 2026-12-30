"""Exercise package selection, wheel contracts, and release authorization offline."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from scripts.ci import package_scope, verify_package
from scripts.verification.verify_distribution import ROOT, VERSION, artifact_names

RELEASE_TARGETS = {
    "x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc", "aarch64-apple-darwin", "x86_64-apple-darwin",
}


def pr(action="synchronize", labels=(), label=None):
    return {"action": action, "pull_request": {"labels": [{"name": name} for name in labels]},
            "label": {"name": label}}


class PackageSelectionTests(unittest.TestCase):
    def test_only_known_prose_skips(self):
        self.assertEqual(package_scope.mode("pull_request", pr(), ["docs/RULES.md", "CONTRIBUTING.md"]), "skip")
        for path in ("README.md", "docs/explanations/PSC001.md", "docs/explanations/PSC002.md",
                     "docs/INSTALLATION.md", "Cargo.toml", "Cargo.lock", "pyproject.toml", "src/lib.rs",
                     "scripts/build/build_manylinux.sh", "scripts/verification/verify_python.py",
                     ".github/workflows/release-artifacts.yml", "docs/unknown.md", "unexpected.input"):
            with self.subTest(path=path):
                self.assertEqual(package_scope.mode("pull_request", pr(), ["CONTRIBUTING.md", path]), "reduced")
        self.assertEqual(package_scope.mode("pull_request", pr(), None), "reduced")
        self.assertEqual(package_scope.mode("pull_request", pr(), []), "reduced")

    def test_label_only_delivery_selects_full_on_prose(self):
        label = "build-all-wheels"
        self.assertEqual(package_scope.mode(
            "pull_request", pr("labeled", [], label), ["CHANGELOG.md"]), "full")
        self.assertEqual(package_scope.mode("pull_request", pr(labels=[label]), ["docs/RULES.md"]), "full")
        self.assertEqual(package_scope.mode("pull_request", pr("unlabeled", [], label), ["src/main.rs"]), "reduced")
        self.assertEqual(package_scope.mode("pull_request", pr("labeled", [label], "unrelated")), "skip")

    def test_manual_modes(self):
        self.assertEqual(package_scope.mode("workflow_dispatch", {}), "reduced")
        self.assertEqual(package_scope.mode("workflow_dispatch", {}, dispatch_full=True), "full")

    def test_dispatch_writes_the_matrix_output_used_by_actions(self):
        with tempfile.TemporaryDirectory() as directory:
            scratch = Path(directory)
            event, output, summary = (scratch / name for name in ("event", "output", "summary"))
            event.write_text("{}")
            for full, expected_mode, count in (("false", "reduced", 1), ("true", "full", 5)):
                with self.subTest(full=full):
                    output.write_text("")
                    env = {"GITHUB_EVENT_NAME": "workflow_dispatch", "GITHUB_EVENT_PATH": str(event),
                           "GITHUB_OUTPUT": str(output), "GITHUB_STEP_SUMMARY": str(summary),
                           "DISPATCH_FULL": full}
                    with patch.dict(os.environ, env):
                        package_scope.main()
                    values = dict(line.split("=", 1) for line in output.read_text().splitlines())
                    self.assertEqual(values["mode"], expected_mode)
                    self.assertEqual(len(json.loads(values["matrix"])["include"]), count)

    def test_compare_merge_parent_and_treat_missing_base_as_uncertain(self):
        base = "d" * 40
        with patch.object(package_scope.subprocess, "check_output",
                          side_effect=[base + "\n", b"README.md\0CONTRIBUTING.md\0"]) as git:
            self.assertEqual(package_scope.changed_paths(base), ["README.md", "CONTRIBUTING.md"])
            self.assertIn("--no-renames", git.call_args.args[0])
        with patch.object(package_scope.subprocess, "check_output", return_value="e" * 40):
            self.assertIsNone(package_scope.changed_paths(base))

    def test_matrix_has_exact_release_inventory(self):
        workflow = (ROOT / package_scope.RELEASE).read_text()
        entries = package_scope.matrix(workflow)
        self.assertEqual({entry["target"] for entry in entries}, RELEASE_TARGETS)
        self.assertEqual(len(entries), 5)
        self.assertEqual([entry for entry in entries if entry["target"] == package_scope.REDUCED_TARGET],
                         [{"os": "ubuntu-24.04", "target": "x86_64-unknown-linux-gnu", "manylinux": "x86_64"}])
        with self.assertRaises(ValueError):
            package_scope.matrix(workflow.replace("aarch64-apple-darwin", "x86_64-apple-darwin"))
        with self.assertRaisesRegex(ValueError, "hosted runner"):
            package_scope.matrix(workflow.replace("macos-15-intel", "self-hosted"))

    def test_package_concurrency_is_scoped_to_relevant_pr_events(self):
        workflows = ROOT / ".github/workflows"
        workflow = (workflows / "ci-package.yml").read_text()
        self.assertIn("pull_request:\n    branches: [main]\n"
                      "    types: [opened, synchronize, reopened, labeled, unlabeled]", workflow)
        self.assertIn("  workflow_dispatch:", workflow)
        # One PR number covers pushes and both label transitions. Unrelated
        # labels and dispatches use the unique run ID instead of the PR number.
        group = ("  group: ci-package-validation-${{ github.event_name == 'pull_request' && "
                 "((github.event.action != 'labeled' && github.event.action != 'unlabeled') || "
                 "github.event.label.name == 'build-all-wheels') && "
                 "format('pr-{0}', github.event.pull_request.number) || "
                 "format('run-{0}', github.run_id) }}")
        self.assertIn(group, workflow.split("jobs:", 1)[0])
        self.assertIn("  cancel-in-progress: ${{ github.event_name == 'pull_request' }}", workflow)
        self.assertIn("if: github.event.action != 'labeled' && github.event.action != 'unlabeled' "
                      "|| github.event.label.name == 'build-all-wheels'", workflow)
        for path in workflows.glob("*.yml"):
            if path.name != "ci-package.yml":
                self.assertNotIn("group: ci-package-validation-", path.read_text())

    def test_workflow_boundaries(self):
        workflows = ROOT / ".github/workflows"
        for name in ("ci-coverage.yml", "docs-links.yml", "ci-package.yml"):
            content = (workflows / name).read_text()
            with self.subTest(name=name):
                self.assertIn("permissions:\n  contents: read", content)
                self.assertEqual(content.count("actions/checkout@"), content.count("persist-credentials: false"))
                self.assertTrue(all(re.fullmatch(r"[a-f0-9]{40}", sha)
                                    for sha in re.findall(r"uses: [^@\n]+@([^ #\n]+)", content)))
                for forbidden in ("pull_request_target:", "secrets:", "environment:", "id-token:",
                                  "actions/cache", "Swatinem/rust-cache", "download-artifact"):
                    self.assertNotIn(forbidden, content)
        package = (workflows / "ci-package.yml").read_text()
        self.assertIn("types: [opened, synchronize, reopened, labeled, unlabeled]", package)
        self.assertNotIn("paths:", package)
        self.assertIn("name: package-validation-${{ matrix.target }}", package)
        self.assertNotIn("package-validation", (workflows / "publish-pypi.yml").read_text())

    @unittest.skipUnless(os.name == "posix" and shutil.which("bash") and shutil.which("jq"),
                         "requires POSIX Bash and jq")
    def test_production_rejects_package_and_pr_run_before_download(self):
        git_sha, tag = "a" * 40, f"v{VERSION}"
        verifier = ROOT / "scripts/verification/verify_release_build.sh"
        with tempfile.TemporaryDirectory() as directory:
            scratch = Path(directory)
            gh = scratch / "gh"
            gh.write_text("#!/bin/sh\n"
                          'case "$2" in\n'
                          "  */actions/workflows/release-artifacts.yml) echo 17 ;;\n"
                          '  */actions/runs/99) printf "%s\\n" "$RUN_DATA" ;;\n'
                          '  *) touch "$DOWNLOAD_ATTEMPTED"; exit 91 ;;\n'
                          "esac\n")
            gh.chmod(0o755)
            for workflow_id, event in ((18, "pull_request"), (18, "workflow_dispatch"), (17, "pull_request")):
                with self.subTest(workflow_id=workflow_id, event=event):
                    data = {"workflow_id": workflow_id, "event": event, "head_sha": git_sha,
                            "head_branch": tag, "status": "completed", "conclusion": "success"}
                    attempted = scratch / "download-attempted"
                    env = dict(os.environ, PATH=f"{scratch}:{os.environ['PATH']}", RUN_ID="99",
                               GITHUB_REF=f"refs/tags/{tag}", GITHUB_REF_NAME=tag, GITHUB_SHA=git_sha,
                               GITHUB_REPOSITORY="owner/pysculpt", RUN_DATA=json.dumps(data),
                               DOWNLOAD_ATTEMPTED=str(attempted))
                    result = subprocess.run(["bash", verifier], cwd=scratch, env=env, capture_output=True)
                    self.assertEqual(result.returncode, 1, result.stderr)
                    self.assertFalse(attempted.exists())


class PackageWheelTests(unittest.TestCase):
    def test_expected_metadata_contents_and_tag(self):
        target = "x86_64-unknown-linux-gnu"
        with tempfile.TemporaryDirectory() as directory:
            wheel = Path(directory) / Path(artifact_names(target)[1]).name
            name = f"pysculpt-{VERSION}"
            info = f"{name}.dist-info"
            for tag in ("manylinux_2_28_x86_64", "win_amd64"):
                with zipfile.ZipFile(wheel, "w") as archive:
                    archive.writestr(f"{name}.data/scripts/pysculpt", b"example")
                    archive.writestr(f"{info}/licenses/LICENSE", "MIT")
                    archive.writestr(f"{info}/RECORD", "")
                    archive.writestr(f"{info}/METADATA", f"Name: pysculpt\nVersion: {VERSION}\n"
                                     "Requires-Python: >=3.9\nLicense-Expression: MIT\n")
                    archive.writestr(f"{info}/WHEEL", f"Tag: py3-none-{tag}\n")
                if tag == "win_amd64":
                    with self.assertRaisesRegex(ValueError, "tags"):
                        verify_package.verify_contents(wheel, target)
                else:
                    verify_package.verify_contents(wheel, target)
