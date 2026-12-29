"""Read and validate the approved release from explicitly trusted registries."""
from dataclasses import dataclass
import hashlib
import http.client
import json
import re
import time
from urllib.error import HTTPError, URLError
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener


@dataclass(frozen=True)
class Registry:
    origin: str
    file_host: str
    label: str


TEST_PYPI = Registry("https://test.pypi.org", "test-files.pythonhosted.org", "TestPyPI")
PYPI = Registry("https://pypi.org", "files.pythonhosted.org", "PyPI")
METADATA_LIMIT = 4 * 1024 * 1024
WHEEL_LIMIT = 100 * 1024 * 1024
CHUNK = 64 * 1024
TRANSIENT_HTTP = {404, 429, 500, 502, 503, 504}


class RegistryError(ValueError):
    """Registry failure with a reason safe to include in a report."""


class Retryable(RegistryError):
    """A missing file or transient request failure may resolve on retry."""


class NoRedirects(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        fp.close()
        raise RegistryError("Registry redirect rejected")


def request(url, accept):
    return build_opener(NoRedirects()).open(Request(url, headers={"Accept": accept}), timeout=30)


def json_response(url, accept):
    with request(url, accept) as response:
        payload = response.read(METADATA_LIMIT + 1)
    if len(payload) > METADATA_LIMIT:
        raise RegistryError("Registry metadata exceeds 4 MiB")
    try:
        data = json.loads(payload)
    except (ValueError, RecursionError):
        raise RegistryError("Invalid registry JSON") from None
    if not isinstance(data, dict):
        raise RegistryError("Registry metadata must be a JSON object")
    return data


def fetch_release(registry, version):
    try:
        return json_response(f"{registry.origin}/pypi/pysculpt/{version}/json", "application/json")
    except HTTPError as error:
        error.close()
        if error.code == 404:
            return None
        raise


def safe_filename(name):
    if isinstance(name, str) and re.fullmatch(r"[a-zA-Z0-9_.+-]{1,200}", name):
        return name
    return "(invalid filename)"


def download_url(registry, name, url):
    if not isinstance(url, str) or not re.fullmatch(r"[!-~]{1,1024}", url):
        raise RegistryError("Invalid distribution URL")
    try:
        parts = urlsplit(url)
        # Exact authority also rejects user info, alternate ports and lookalike hosts.
        if (parts.scheme == "https" and parts.netloc == registry.file_host
                and not parts.query and not parts.fragment
                and re.fullmatch(r"/packages/(?:[a-zA-Z0-9_-]+/)*" + re.escape(name), parts.path)):
            return url
    except ValueError:
        pass
    raise RegistryError(f"Untrusted distribution URL or filename for {safe_filename(name)}")


def checked_files(registry, manifest, entries, *, simple, observed):
    matched = {}
    observed.extend(safe_filename(entry["filename"]) for entry in entries[:32])
    if len(entries) > 32:
        observed.append("(inventory truncated)")
    for entry in entries:
        name = entry["filename"]
        if name not in manifest["files"] or name in matched:
            raise RegistryError(f"Unexpected or duplicate distribution: {safe_filename(name)}")
        if entry.get("yanked", False if simple else None) is not False:
            raise RegistryError(f"Yanked distribution: {name}")
        if not simple and entry["packagetype"] != "bdist_wheel":
            raise RegistryError(f"Unexpected distribution type: {name}")
        if entry["hashes" if simple else "digests"]["sha256"] != manifest["files"][name]:
            raise RegistryError(f"Advertised SHA256 mismatch: {name}")
        matched[name] = download_url(registry, name, entry["url"])
    return matched


def release_files(registry, manifest, data, observed=None):
    if data is None:
        return {}
    if data["info"]["name"] != "pysculpt" or data["info"]["version"] != manifest["version"]:
        raise RegistryError("Registry package/version mismatch")
    return checked_files(registry, manifest, data["urls"], simple=False,
                         observed=[] if observed is None else observed)


def simple_files(registry, manifest, observed):
    data = json_response(f"{registry.origin}/simple/pysculpt/", "application/vnd.pypi.simple.v1+json")
    if data["name"] != "pysculpt":
        raise RegistryError("Simple API package mismatch")
    # The Simple API lists the entire project. Select filenames for this release,
    # including sdists and non-approved wheels so they cannot escape the inventory check.
    stem = f"pysculpt-{manifest['version']}"
    entries = [entry for entry in data["files"]
               if entry["filename"].startswith(f"{stem}-")
               or entry["filename"] in (f"{stem}.tar.gz", f"{stem}.zip")]
    return checked_files(registry, manifest, entries, simple=True, observed=observed)


def download(name, url, expected, destination):
    checksum = hashlib.sha256()
    size = 0
    with request(url, "application/octet-stream") as response, destination.open("wb") as file:
        while block := response.read(CHUNK):
            size += len(block)
            if size > WHEEL_LIMIT:
                raise RegistryError(f"Distribution exceeds 100 MiB: {name}")
            checksum.update(block)
            file.write(block)
    if checksum.hexdigest() != expected:
        raise RegistryError(f"Downloaded SHA256 mismatch: {name}")


def wait_for_inventory(registry, manifest, directory, report, *, attempts=12, pause=time.sleep):
    expected = manifest["files"]
    for attempt in range(1, attempts + 1):
        report["attempts"].append({"number": attempt, "status": "checking"})
        row = report["attempts"][-1]
        report.update(json_files=[], simple_files=[], byte_checksums={}, advertised_checksums=False)
        try:
            release = release_files(registry, manifest, fetch_release(registry, manifest["version"]),
                                    report["json_files"])
            simple = simple_files(registry, manifest, report["simple_files"])
            absent = expected.keys() - (release.keys() & simple.keys())
            if absent:
                raise Retryable(f"Missing from JSON or Simple API: {', '.join(sorted(absent))}")
            if release != simple:
                raise RegistryError("JSON and Simple APIs disagree on wheel download URLs")
            report["advertised_checksums"] = True
            for name, url in sorted(simple.items()):
                download(name, url, expected[name], directory / name)
                report["byte_checksums"][name] = expected[name]
        except HTTPError as error:
            error.close()
            row["status"] = f"HTTP {error.code}"
            if error.code not in TRANSIENT_HTTP:
                raise RegistryError(f"Registry request failed with HTTP {error.code}") from None
        except (URLError, TimeoutError, ConnectionError, http.client.IncompleteRead):
            row["status"] = "Transient network or incomplete response"
        except Retryable as error:
            row["status"] = str(error)
        except RegistryError as error:
            row["status"] = str(error)
            raise
        except (KeyError, TypeError, AttributeError, RecursionError):
            row["status"] = "Malformed registry metadata"
            raise RegistryError(row["status"]) from None
        else:
            row["status"] = "Verified"
            return
        if attempt < attempts:
            pause(15)
    raise RegistryError(f"Registry propagation retries exhausted. Last attempt: {row['status']}")
