"""Check public Markdown targets and summarize internal and external findings."""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor, as_completed
from contextlib import closing
import html
import http.client
import ipaddress
import json
import os
from pathlib import Path
import socket
import ssl
import subprocess
import sys
import time
from urllib.parse import urldefrag, urljoin, urlsplit

TIMEOUT = 6
SCAN_TIMEOUT = 180
RETRIES = 1
CONCURRENCY = 4
REDIRECT_LIMIT = 4
TLS = ssl.create_default_context()
FIXTURE_DOCS = {"tests/fixtures/python_syntax/README.md",
                "tests/tooling/fixtures/publication/README.md"}
GITHUB_DOCS = {".github/CODE_OF_CONDUCT.md", ".github/SECURITY.md",
               ".github/pull_request_template.md"}


def public_doc(path):
    name = path.as_posix()
    if not (len(path.parts) == 1 or path.parts[0] in {"docs", "just", "scripts", "tests"}
            or name in GITHUB_DOCS):
        return False
    return (path.parts[:2] not in {("tests", "fixtures"), ("tests", "tooling")}
            or name in FIXTURE_DOCS or name == "tests/tooling/README.md")


def public_markdown():
    tracked = subprocess.check_output(["git", "ls-files", "-z", "--", "*.md"])
    for name in filter(None, map(os.fsdecode, tracked.split(b"\0"))):
        path = Path(name)
        if public_doc(path):
            if path.is_file() and not path.is_symlink() and Path.cwd() in path.resolve().parents:
                yield f"./{name}"
            else:
                raise ValueError(f"Expected a tracked Markdown file inside the checkout: {name!r}")


def lychee(options, files, timeout=60):
    env = {key: value for key, value in os.environ.items()
           if key.upper() not in {"GITHUB_TOKEN", "GH_TOKEN", "GITHUB_ENTERPRISE_TOKEN", "GH_ENTERPRISE_TOKEN"}}
    return subprocess.run(
        ["lychee", "--config", ".github/lychee.toml", "--root-dir", str(Path.cwd()),
         "--format", "json", *options, "--", *files],
        env=env, stdout=subprocess.PIPE, text=True, timeout=timeout, check=False,
    )


def internal_report(report):
    stats = (f"Checked {report['total'] - report['excludes']} link occurrences. "
             f"{report['successful']} passed, {report['errors']} failed, "
             f"{report['excludes']} excluded. Offline mode excludes remote links.")
    findings = [(source, entry["url"], entry["status"].get("details", entry["status"]["text"]))
                for group in ("error_map", "timeout_map")
                for source, entries in report[group].items() for entry in entries]
    return stats, findings


def classify(status):
    if 200 <= status < 300:
        return "OK"
    if status in {401, 403, 407, 451}:
        return "Access restricted"
    if status == 429:
        return "Rate limited"
    if status in {408, 425} or 500 <= status < 600:
        return "Transient"
    return "Broken"


def public_address(address):
    ip = ipaddress.ip_address(address)
    if ip.version == 6:
        # Exclude transition and translation mechanisms that can embed IPv4.
        if (ip.ipv4_mapped or ip.sixtofour or ip.teredo
                or ip in ipaddress.ip_network("64:ff9b::/96")
                or ip in ipaddress.ip_network("64:ff9b:1::/48")):
            return False
    return ip.is_global and not (ip.is_multicast or ip.is_reserved)


class Excluded(ValueError):
    """The URL falls outside the public HTTP request policy."""


def endpoint(url):
    try:
        parsed = urlsplit(url)
        port = 443 if parsed.scheme == "https" else 80
        if (parsed.scheme not in {"http", "https"} or not parsed.hostname
                or parsed.username is not None or parsed.password is not None
                or parsed.port not in {None, port}):
            raise Excluded("Only public HTTP(S) on default ports without URL credentials is checked")
    except ValueError as error:
        raise Excluded(str(error)) from error
    addresses = socket.getaddrinfo(parsed.hostname, port, type=socket.SOCK_STREAM)
    if not addresses:
        raise OSError("DNS returned no addresses")
    if any(not public_address(entry[4][0]) for entry in addresses):
        raise Excluded("DNS resolved to a non-public or special-use address")
    # Prefer IPv4 where available, including on runners without IPv6 routes.
    family, kind, protocol, _, address = min(addresses, key=lambda entry: entry[0] != socket.AF_INET)
    return parsed, port, (family, kind, protocol), address


def request(url, method):
    parsed, port, socket_args, address = endpoint(url)
    path = parsed.path or "/"
    if parsed.query:
        path += f"?{parsed.query}"
    # Pin the socket to the address we validated. HTTP keeps the original Host,
    # and TLS still authenticates that hostname. No proxy or cookie jar is used.
    with closing(http.client.HTTPConnection(parsed.hostname, port, timeout=TIMEOUT)) as connection:
        connection.sock = socket.socket(*socket_args)
        connection.sock.settimeout(TIMEOUT)
        connection.sock.connect(address)
        if parsed.scheme == "https":
            connection.sock = TLS.wrap_socket(connection.sock, server_hostname=parsed.hostname)
        connection.request(method, path, headers={"User-Agent": "pysculpt-docs-link-check"})
        with closing(connection.getresponse()) as response:
            return response.status, response.getheader("Location")


def check_url(url):
    for attempt in range(RETRIES + 1):
        try:
            current = url
            for _ in range(REDIRECT_LIMIT + 1):
                status, location = request(current, "HEAD")
                if status in {403, 404, 405, 410, 501}:
                    status, location = request(current, "GET")
                if status not in {301, 302, 303, 307, 308} or not location:
                    category, detail = classify(status), f"HTTP {status}"
                    break
                try:
                    current = urldefrag(urljoin(current, location)).url
                except ValueError:
                    return "Broken", f"Malformed HTTP {status} redirect target"
            else:
                return "Broken", "Redirect limit exceeded"
        except Excluded as error:
            return "Excluded", str(error)
        except (OSError, http.client.HTTPException, UnicodeError) as error:
            category, detail = "Transient", str(error) or type(error).__name__
        if category != "Transient" or attempt == RETRIES:
            return category, detail
        time.sleep(1)


def scan_worker(urls):
    # The parent can terminate this entire process even while getaddrinfo()
    # blocks, or while a peer keeps a socket alive by slowly sending headers.
    with ThreadPoolExecutor(max_workers=CONCURRENCY) as executor:
        checks = {executor.submit(check_url, url): url for url in urls}
        for future in as_completed(checks):
            print(json.dumps([checks[future], *future.result()]), flush=True)


def network_results(urls, deadline):
    if not urls or deadline <= time.monotonic():
        return {}
    command = [sys.executable, "-B", __file__, "--external-worker"]
    try:
        scan = subprocess.run(
            command, input=json.dumps(list(urls)).encode(), stdout=subprocess.PIPE,
            timeout=max(0, deadline - time.monotonic()), check=False,
        )
        output = scan.stdout
        if scan.returncode != 0:
            print(f"Link scan subprocess exited with status {scan.returncode}", file=sys.stderr)
    except subprocess.TimeoutExpired as error:
        print("External link scan deadline exhausted.", file=sys.stderr)
        output = error.stdout or b""
    # A kill can interrupt a write. Only newline-terminated results count.
    return {url: (category, detail) for url, category, detail in
            (json.loads(line) for line in output.split(b"\n")[:-1])}


def external_report(dump, deadline):
    sources = {}
    excluded = {}
    for line in dump.splitlines():
        entry = json.loads(line)
        url = urldefrag(entry["url"]).url
        if urlsplit(url).scheme not in {"http", "https"}:
            continue
        group = excluded if entry["excluded"] else sources
        group.setdefault(url, set()).add(entry["source"])
    for url in sources:
        excluded.pop(url, None)
    findings = [(", ".join(sorted(names)), url, "Excluded: Lychee configuration")
                for url, names in excluded.items()]
    counts = Counter({"Excluded": len(excluded)})
    results = network_results(sources, deadline)
    for url, names in sources.items():
        category, detail = results.get(url, ("Unresolved", "Scan ended before verification"))
        counts[category] += 1
        if category != "OK":
            findings.append((", ".join(sorted(names)), url, f"{category}: {detail}"))
    transient = counts["Transient"] + counts["Rate limited"] + counts["Access restricted"]
    eligible = counts["OK"] + counts["Broken"] + transient + counts["Unresolved"]
    if counts["Broken"]:
        outcome = "FAILED"
    elif not eligible or transient or counts["Unresolved"]:
        outcome = "INCOMPLETE"
    else:
        outcome = "SUCCESS"
    stats = (f"{outcome}. Verified: {counts['OK']}, Broken: {counts['Broken']}, "
             f"Transient: {transient}, Excluded: {counts['Excluded']}, "
             f"Unresolved: {counts['Unresolved']}.")
    if not eligible:
        stats += " No eligible HTTP(S) URLs."
    return stats, findings, outcome


def relevant_docs(paths):
    for name in paths:
        path = Path(name)
        if name in {".github/lychee.toml", ".github/workflows/docs-links.yml",
                    "scripts/ci/check_links.py"} or (path.suffix == ".md" and public_doc(path)):
            return True
    return False


def select_external():
    from scripts.ci.package_scope import changed_paths

    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text(encoding="utf-8"))
    paths = changed_paths(event["pull_request"]["base"]["sha"])
    if paths is None:
        raise ValueError("Could not verify the PR file diff for external link selection")
    with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as file:
        print(f"external={'true' if relevant_docs(paths) else 'false'}", file=file)


def publish(title, stats, findings):
    print(f"{title}: {stats}")
    rows = []
    for source, url, detail in findings:
        row = " | ".join(" ".join(str(value).splitlines()) for value in (source, url, detail))
        print(f"Link: {row}")
        rows.append(html.escape(row))
    if summary := os.getenv("GITHUB_STEP_SUMMARY"):
        with Path(summary).open("a", encoding="utf-8") as file:
            print(f"## {title}\n\n{stats}\n", file=file)
            if rows:
                print("<pre>", *rows, "</pre>", sep="\n", file=file)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--external", action="store_true")
    modes.add_argument("--select-external", action="store_true")
    modes.add_argument("--external-worker", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.external_worker:
        scan_worker(json.load(sys.stdin))
        return 0
    title = ("External documentation links" if args.external or args.select_external
             else "Internal documentation links")
    try:
        if args.select_external:
            select_external()
            return 0
        deadline = time.monotonic() + SCAN_TIMEOUT
        files = list(public_markdown())
        if not files:
            raise ValueError("No public Markdown found")
        if args.external:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("Scan deadline expired before URL discovery")
            scan = lychee(["--dump", "--scheme", "http", "--scheme", "https"],
                          files, timeout=min(remaining, 60))
            scan.check_returncode()
            stats, findings, outcome = external_report(scan.stdout, deadline)
            failed = outcome != "SUCCESS"
        else:
            scan = lychee(["--offline"], files)
            if scan.returncode != 2:
                scan.check_returncode()
            stats, findings = internal_report(json.loads(scan.stdout))
            failed = scan.returncode != 0
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        stats = ("INCOMPLETE. Link checker could not determine the URL inventory."
                 if args.external or args.select_external else "Link checker could not complete.")
        publish(title, stats, [("Checker", "", str(error))])
        return 1
    publish(title, f"{len(files)} Markdown files. {stats}", findings)
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
