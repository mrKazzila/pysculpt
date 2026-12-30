"""Static checks for runner job limits and the existing CI scheduling contract."""
from pathlib import Path
import re
import unittest

WORKFLOWS = Path(__file__).resolve().parents[2] / ".github/workflows"


class WorkflowTimeoutTests(unittest.TestCase):
    def test_every_runner_job_has_a_timeout_and_callers_do_not(self):
        runners = 0
        callers = 0
        for workflow in sorted(WORKFLOWS.glob("*.yml")):
            jobs = workflow.read_text().split("\njobs:\n", 1)[1]
            sections = re.split(r"^  ([\w-]+):\n", jobs, flags=re.MULTILINE)
            for name, body in zip(sections[1::2], sections[2::2]):
                with self.subTest(workflow=workflow.name, job=name):
                    if re.search(r"^    runs-on:", body, re.MULTILINE):
                        runners += 1
                        self.assertRegex(body, r"(?m)^    timeout-minutes: (?:[1-9][0-9]*|\$\{\{ matrix\.timeout \}\})$")
                    elif re.search(r"^    uses:", body, re.MULTILINE):
                        callers += 1
                        self.assertNotIn("\n    timeout-minutes:", "\n" + body)
                    else:
                        self.fail("Unrecognized job structure")
        self.assertGreater(runners, 0)
        self.assertGreater(callers, 0)

    def test_check_all_and_ci_concurrency_keep_existing_behavior(self):
        checks = (WORKFLOWS / "ci.yml").read_text()
        check_all = checks.split("  check_all:\n", 1)[1]
        self.assertIn("needs: [lint, test, msrv, tooling, workflow_security, dependencies]", check_all)
        self.assertIn("if: always()", check_all)
        self.assertIn('length > 0 and all(.[]; .result == "success")', check_all)
        self.assertIn("platform: Linux, timeout: 15", checks)
        self.assertIn("platform: Windows, timeout: 20", checks)
        for file in ("ci.yml", "ci-macos.yml"):
            content = (WORKFLOWS / file).read_text()
            with self.subTest(file=file):
                self.assertIn("format('run-{0}-{1}', github.run_id, inputs.invocation)", content)
                self.assertIn("cancel-in-progress: ${{ inputs.invocation == '' && github.event_name == 'pull_request' }}",
                              content)

    def test_release_controller_execution_budget_and_gate_separation(self):
        controller = (WORKFLOWS / "release-retry.yml").read_text()
        self.assertIn("timeout-minutes: 190", controller)
        self.assertIn("cancel-in-progress: false", controller)
        self.assertIn("workflows: ['Release / Build artifacts']", controller)
        self.assertNotIn("Publish to PyPI", controller)
        publication = (WORKFLOWS / "publish-pypi.yml").read_text()
        self.assertIn("group: pypi-${{ github.ref }}", publication)
        self.assertNotIn("cancel-in-progress:", publication)


if __name__ == "__main__":
    unittest.main()
