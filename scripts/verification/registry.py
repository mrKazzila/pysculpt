"""Read and validate the approved release from explicitly trusted registries."""
from dataclasses import dataclass
import hashlib
import http.client
import json
import re
import socket
import ssl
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


def response_chunks(response, limit, limit_message):
    lengths = response.headers.get_all("Content-Length", [])
    length = None
    if lengths:
        if (len(lengths) != 1 or not re.fullmatch(r"[0-9]+", lengths[0].strip(" \t"))
                or response.headers.get("Transfer-Encoding") is not None):
            raise Retryable("Transport failure: invalid or conflicting Content-Length")
        try:
            length = int(lengths[0])
        except ValueError:
            raise Retryable("Transport failure: invalid Content-Length") from None
        if length > limit:
            raise RegistryError(limit_message)
    size = 0
    while block := response.read(min(CHUNK, limit - size + 1)):
        size += len(block)
        if size > limit:
            raise RegistryError(limit_message)
        if length is not None and size > length:
            raise Retryable("Transport failure: response exceeds Content-Length")
        yield block
    if length is not None and size != length:
        raise Retryable("Transport failure: premature EOF before Content-Length")


def json_object(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise RegistryError("Ambiguous registry metadata: duplicate JSON member")
    return result


def json_response(url, accept):
    with request(url, accept) as response:
        payload = b"".join(response_chunks(response, METADATA_LIMIT, "Registry metadata exceeds 4 MiB"))
    try:
        data = json.loads(payload, object_pairs_hook=json_object)
    except RegistryError:
        raise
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
    if isinstance(name, str) and re.fullmatch(r"[a-zA-Z0-9_.+!-]{1,200}", name):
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
    # Only the read-only verification jobs need PEP 440 and distribution filename parsing.
    from packaging.utils import canonicalize_name, parse_sdist_filename, parse_wheel_filename
    from packaging.version import Version

    data = json_response(f"{registry.origin}/simple/pysculpt/", "application/vnd.pypi.simple.v1+json")
    if not isinstance(data["name"], str) or canonicalize_name(data["name"]) != "pysculpt":
        raise RegistryError("Simple API package mismatch")
    version = Version(manifest["version"])
    entries = []
    if not isinstance(data["files"], list):
        raise RegistryError("Malformed Simple API distribution inventory")
    for entry in data["files"]:
        filename = entry["filename"]
        try:
            if safe_filename(filename) != filename:
                raise ValueError
            parse = parse_wheel_filename if filename.endswith(".whl") else parse_sdist_filename
            name, release, *_ = parse(filename)
        except ValueError:
            raise RegistryError(f"Malformed Simple API distribution: {safe_filename(filename)}") from None
        if name != "pysculpt":
            raise RegistryError(f"Simple API distribution belongs to another project: {filename}")
        if release == version:
            entries.append(entry)
    return checked_files(registry, manifest, entries, simple=True, observed=observed)


def download(name, url, expected, destination):
    checksum = hashlib.sha256()
    partial = destination.with_suffix(".part")
    try:
        with request(url, "application/octet-stream") as response, partial.open("wb") as file:
            for block in response_chunks(response, WHEEL_LIMIT, f"Distribution exceeds 100 MiB: {name}"):
                checksum.update(block)
                file.write(block)
        if checksum.hexdigest() != expected:
            raise RegistryError(f"Integrity failure: Downloaded SHA256 mismatch: {name}")
        partial.replace(destination)
    finally:
        partial.unlink(missing_ok=True)


def network_status(error):
    reason = error.reason if isinstance(error, URLError) else error
    if isinstance(reason, ssl.SSLCertVerificationError):
        raise RegistryError("Security failure: TLS certificate or hostname verification failed") from None
    if isinstance(reason, (http.client.IncompleteRead, ssl.SSLEOFError)):
        return "Transport failure: premature EOF"
    if isinstance(reason, ssl.SSLError):
        raise RegistryError("Security failure: TLS request failed") from None
    if (isinstance(reason, (TimeoutError, ConnectionResetError, ConnectionAbortedError, BrokenPipeError))
            or isinstance(reason, socket.gaierror) and reason.errno == socket.EAI_AGAIN):
        return "Transport failure: transient connection error"
    raise RegistryError("Transport failure: non-retryable request error") from None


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
            row["status"] = f"Registry HTTP {error.code}"
            if error.code not in TRANSIENT_HTTP:
                raise RegistryError(f"Registry request failed with HTTP {error.code}") from None
        except (URLError, TimeoutError, ConnectionError, http.client.IncompleteRead, ssl.SSLError,
                socket.gaierror) as error:
            try:
                row["status"] = network_status(error)
            except RegistryError as failure:
                row["status"] = str(failure)
                raise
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
    status = row["status"]
    if status.startswith("Transport failure:"):
        raise RegistryError(f"{status}; retry budget exhausted")
    raise RegistryError(f"Registry propagation retries exhausted. Last attempt: {status}")
