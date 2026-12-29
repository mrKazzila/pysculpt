"""Regression cases for documentation link findings and request policy."""
from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

from scripts.ci import check_links as links


class LinkTests(unittest.TestCase):
    def test_internal_failure_has_source_and_reason(self):
        report = {"total": 3, "successful": 1, "errors": 1, "excludes": 1,
                  "error_map": {"README.md": [
                      {"url": "file:///example.md#heading",
                       "status": {"text": "Cannot find fragment"}},
                  ]}, "timeout_map": {}}
        stats, rows = links.internal_report(report)
        self.assertIn("1 failed, 1 excluded", stats)
        self.assertEqual(rows, [("README.md", "file:///example.md#heading", "Cannot find fragment")])

    @unittest.skipUnless(shutil.which("lychee"), "requires optional Lychee CLI")
    def test_lychee_accepts_github_heading_slugs_and_detects_broken_internal_links(self):
        with tempfile.TemporaryDirectory() as directory:
            page = Path(directory) / "source.md"
            page.write_text("# A heading\n\n## Repeated\n\n## Repeated\n\n"
                            "[valid](#a-heading)\n\n[duplicate](#repeated-1)\n\n"
                            "[bad anchor](#missing)\n\n[bad path](missing.md)\n")
            result = links.lychee(["--offline"], [str(page)])
        self.assertEqual(result.returncode, 2, result.stderr)
        stats, rows = links.internal_report(json.loads(result.stdout))
        self.assertIn("2 passed, 2 failed", stats)
        self.assertEqual({detail for _, _, detail in rows}, {
            "Cannot find fragment", "File not found. Check if file exists and path is correct",
        })

    def test_http_failure_classification(self):
        for status, category in ((200, "OK"), (404, "Broken"), (410, "Broken"),
                                 (403, "Access restricted"), (401, "Access restricted"),
                                 (429, "Rate limited"), (503, "Transient"), (408, "Transient")):
            with self.subTest(status=status):
                self.assertEqual(links.classify(status), category)

    @staticmethod
    def dump(*urls, excluded=False):
        return "\n".join(json.dumps({"url": url, "source": "README.md", "excluded": excluded})
                         for url in urls)

    def test_summary_deduplicates_urls_and_keeps_each_outcome(self):
        url = "https://example.com/a"
        data = (self.dump(url, url + "#b") + "\n"
                + json.dumps({"url": url, "source": "docs/b.md", "excluded": False}))
        cases = (("OK", "SUCCESS", "Verified"), ("Broken", "FAILED", "Broken"),
                 ("Transient", "INCOMPLETE", "Transient"),
                 ("Rate limited", "INCOMPLETE", "Transient"),
                 ("Access restricted", "INCOMPLETE", "Transient"),
                 ("Excluded", "INCOMPLETE", "Excluded"))
        for category, expected, counter in cases:
            with self.subTest(category=category), patch.object(
                    links, "network_results", return_value={url: (category, "detail")}) as check:
                stats, rows, outcome = links.external_report(data, 10)
                check.assert_called_once_with({url: {"README.md", "docs/b.md"}}, 10)
                self.assertEqual(outcome, expected)
                if category != "OK":
                    self.assertEqual(rows[0][0], "README.md, docs/b.md")
                self.assertIn(f"{counter}: 1", stats)

    def test_empty_eligible_set_is_explicit(self):
        with patch.object(links.subprocess, "run") as run:
            stats, _, outcome = links.external_report(
                self.dump("https://example.com", excluded=True), float("inf"))
        run.assert_not_called()
        self.assertEqual(outcome, "INCOMPLETE")
        self.assertIn("No eligible HTTP(S) URLs", stats)
        self.assertIn("Excluded: 1", stats)

    def test_all_dns_failures_and_connection_timeouts_are_non_success(self):
        url = "https://example.com"
        public = (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("8.8.8.8", 443))
        for dns_error in (socket.gaierror(socket.EAI_AGAIN, "DNS failed"), None):
            with (self.subTest(dns_error=dns_error),
                  patch.object(links.time, "sleep"),
                  patch.object(links.socket, "getaddrinfo", side_effect=dns_error,
                               return_value=[public]) as resolve,
                  patch.object(links.socket, "socket") as connect):
                connect.return_value.connect.side_effect = TimeoutError("connection timed out")
                result = links.check_url(url)
                self.assertEqual(resolve.call_count, links.RETRIES + 1)
                if dns_error:
                    connect.assert_not_called()
                else:
                    connect.return_value.connect.assert_called_with(("8.8.8.8", 443))
                self.assertEqual(result[0], "Transient")
                with (patch.object(links, "network_results", return_value={url: result}),
                      patch.object(links, "public_markdown", return_value=["README.md"]),
                      patch.object(links, "lychee", return_value=Mock(stdout=self.dump(url))),
                      patch.object(links.sys, "argv", ["check_links.py", "--external"]),
                      patch.object(links, "publish") as publish):
                    self.assertEqual(links.main(), 1)
                    self.assertIn("INCOMPLETE. Verified: 0", publish.call_args.args[1])
                    self.assertIn("Transient: 1", publish.call_args.args[1])

    def test_deadline_kills_a_stalled_worker_and_preserves_partial_results(self):
        good, bad, stalled = ("https://example.com/" + name for name in ("ok", "broken", "stall"))
        # Run the real subprocess timeout path with a deterministic substitute
        # for the network worker, including an interrupted final result.
        real_run = subprocess.run
        worker = ("import json, sys, time; json.load(sys.stdin); "
                  f"print(json.dumps([{good!r}, 'OK', 'HTTP 200']), flush=True); "
                  f"print(json.dumps([{bad!r}, 'Broken', 'HTTP 404']), flush=True); "
                  "print('[', end='', flush=True); time.sleep(60)")

        def start_worker(_, **kwargs):
            return real_run([sys.executable, "-B", "-c", worker], **kwargs)

        with patch.object(links.subprocess, "run", side_effect=start_worker):
            start = links.time.monotonic()
            stats, rows, outcome = links.external_report(
                self.dump(good, bad, stalled), start + 1.5)
            self.assertLess(links.time.monotonic() - start, 8)
        self.assertEqual(outcome, "FAILED")
        self.assertIn("Verified: 1, Broken: 1, Transient: 0, Excluded: 0, Unresolved: 1", stats)
        self.assertEqual({url for _, url, _ in rows}, {bad, stalled})

    def test_malformed_redirect_preserves_other_worker_results(self):
        malformed = "https://example.com/redirect"
        missing = "https://example.com/missing"
        responses = {malformed: (302, "http://["), missing: (404, None)}
        output = io.StringIO()

        with (patch.object(links, "CONCURRENCY", 1),
              patch.object(links, "request", side_effect=lambda url, _: responses[url]),
              redirect_stdout(output)):
            links.scan_worker([malformed, missing])

        results = {url: (category, detail) for url, category, detail in
                   map(json.loads, output.getvalue().splitlines())}
        self.assertEqual(results, {
            malformed: ("Broken", "Malformed HTTP 302 redirect target"),
            missing: ("Broken", "HTTP 404"),
        })

    def test_expired_deadline_does_not_start_network_scan(self):
        with patch.object(links.subprocess, "run") as run:
            stats, _, outcome = links.external_report(self.dump("https://example.com"), 0)
        run.assert_not_called()
        self.assertEqual(outcome, "INCOMPLETE")
        self.assertIn("Unresolved: 1", stats)

    def test_partial_verification_without_confirmed_breakage_is_incomplete(self):
        good, stalled = "https://example.com/a", "https://example.com/b"
        with patch.object(links, "network_results", return_value={good: ("OK", "HTTP 200")}):
            stats, _, outcome = links.external_report(self.dump(good, stalled), 10)
        self.assertEqual(outcome, "INCOMPLETE")
        self.assertIn("Verified: 1, Broken: 0, Transient: 0, Excluded: 0, Unresolved: 1", stats)

    def test_pr_offline_trigger_is_unfiltered_and_external_scan_is_advisory(self):
        workflow = (Path(links.__file__).resolve().parents[2] /
                    ".github/workflows/docs-links.yml").read_text()
        trigger = workflow.split("  schedule:", 1)[0]
        self.assertIn("  pull_request:\n    branches: [main]", trigger)
        self.assertIn("types: [opened, synchronize, reopened, edited]", trigger)
        self.assertNotIn("paths", trigger)
        self.assertIn("  workflow_dispatch:", workflow)
        self.assertIn("github.event_name != 'pull_request' || steps.external.outputs.external == 'true'",
                      workflow)
        self.assertIn("continue-on-error: ${{ github.event_name == 'pull_request' }}", workflow)
        for paths in (["scripts/tool.sh"], ["src/lib.rs"], ["docs/schema.json"]):
            self.assertFalse(links.relevant_docs(paths))
        for path in ("README.md", ".github/SECURITY.md", "docs/nested/page.md",
                     ".github/lychee.toml", "scripts/ci/check_links.py"):
            self.assertTrue(links.relevant_docs([path]))

    @unittest.skipUnless(shutil.which("lychee"), "requires optional Lychee CLI")
    def test_renamed_or_deleted_non_markdown_target_breaks_unchanged_source(self):
        for rename in (True, False):
            with self.subTest(rename=rename), tempfile.TemporaryDirectory() as directory:
                source = Path(directory) / "readme.md"
                target = Path(directory) / "example.txt"
                content = "[example](example.txt)\n"
                source.write_text(content)
                target.write_text("target")
                self.assertEqual(links.lychee(["--offline"], [str(source)]).returncode, 0)
                if rename:
                    target.rename(target.with_name("renamed.txt"))
                else:
                    target.unlink()
                result = links.lychee(["--offline"], [str(source)])
                self.assertEqual(result.returncode, 2)
                _, rows = links.internal_report(json.loads(result.stdout))
                self.assertTrue(rows[0][1].endswith("/example.txt"))
                self.assertEqual(source.read_text(), content)

    def test_retries_network_errors_but_not_rate_limits(self):
        with patch.object(links.time, "sleep"), patch.object(
                links, "request", side_effect=[TimeoutError(), (429, None)]) as request:
            self.assertEqual(links.check_url("https://example.com"), ("Rate limited", "HTTP 429"))
        self.assertEqual(request.call_count, 2)

    def test_private_dns_and_redirects_never_open_a_socket(self):
        public = (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("8.8.8.8", 443))
        private = (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("169.254.169.254", 443))
        with patch.object(links.socket, "getaddrinfo", return_value=[public, private]), patch.object(
                links.socket, "socket") as connect:
            self.assertEqual(links.check_url("https://example.com")[0], "Excluded")
            connect.assert_not_called()
        network_request = links.request
        def redirect(url, method):
            if url == "https://example.com":
                return 302, "http://127.0.0.1/"
            return network_request(url, method)

        with patch.object(links, "request", side_effect=redirect), patch.object(
                links.socket, "socket") as connect:
            self.assertEqual(links.check_url("https://example.com")[0], "Excluded")
            connect.assert_not_called()

    def test_tls_uses_original_hostname_with_validated_numeric_connection(self):
        public = (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("8.8.8.8", 443))
        with (patch.object(links.socket, "getaddrinfo", return_value=[public]),
              patch.object(links.socket, "socket") as connect,
              patch.object(links.TLS, "wrap_socket") as wrap,
              patch.object(links.http.client.HTTPConnection, "request"),
              patch.object(links.http.client.HTTPConnection, "getresponse") as response):
            response.return_value.status = 200
            self.assertEqual(links.check_url("https://example.com")[0], "OK")
        connect.return_value.connect.assert_called_once_with(("8.8.8.8", 443))
        wrap.assert_called_once_with(connect.return_value, server_hostname="example.com")

    def test_credentials_and_nonstandard_ports_are_excluded_before_dns(self):
        with patch.object(links.socket, "getaddrinfo") as resolve:
            for url in ("https://user:pass@example.com/", "http://example.com:8080/"):
                self.assertEqual(links.check_url(url)[0], "Excluded")
            resolve.assert_not_called()
