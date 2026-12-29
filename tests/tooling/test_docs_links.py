"""Regression cases for documentation link findings and request policy."""
import json
from pathlib import Path
import shutil
import socket
import tempfile
import unittest
from unittest.mock import patch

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

    def test_summary_deduplicates_urls_and_fails_only_on_broken_links(self):
        data = ('{"url":"https://example.com/a","source":"README.md","excluded":false}\n'
                '{"url":"https://example.com/a#b","source":"docs/b.md","excluded":false}\n')
        for category in ("Broken", "Transient", "Rate limited", "Access restricted", "Excluded"):
            with self.subTest(category=category), patch.object(
                    links, "check_url", return_value=(category, "detail")) as check:
                stats, rows, failed = links.external_report(data)
                check.assert_called_once_with("https://example.com/a")
                self.assertEqual(failed, category == "Broken")
                self.assertEqual(rows[0][0], "README.md, docs/b.md")
                self.assertIn(f"{category}: 1", stats)

    def test_retries_network_errors_but_not_rate_limits(self):
        with patch.object(links.time, "sleep"), patch.object(
                links, "request", side_effect=[TimeoutError(), (429, None)]) as request:
            self.assertEqual(links.check_url("https://example.com"), ("Rate limited", "HTTP 429"))
        self.assertEqual(request.call_count, 2)

    def test_private_dns_and_redirects_never_open_a_socket(self):
        public = (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("8.8.8.8", 443))
        private = (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("169.254.169.254", 443))
        with patch.object(links.socket, "getaddrinfo", return_value=[public, private]), patch.object(
                links.socket, "create_connection") as connect:
            self.assertEqual(links.check_url("https://example.com")[0], "Excluded")
            connect.assert_not_called()
        network_request = links.request
        def redirect(url, method):
            if url == "https://example.com":
                return 302, "http://127.0.0.1/"
            return network_request(url, method)

        with patch.object(links, "request", side_effect=redirect), patch.object(
                links.socket, "create_connection") as connect:
            self.assertEqual(links.check_url("https://example.com")[0], "Excluded")
            connect.assert_not_called()

    def test_credentials_and_nonstandard_ports_are_excluded_before_dns(self):
        with patch.object(links.socket, "getaddrinfo") as resolve:
            for url in ("https://user:pass@example.com/", "http://example.com:8080/"):
                self.assertEqual(links.check_url(url)[0], "Excluded")
            resolve.assert_not_called()
