# Release verification

GitHub Actions runs these scripts from the repository root.

| Script | Interface |
| --- | --- |
| [verify_distribution.py](verify_distribution.py) | `python -B -m scripts.verification.verify_distribution <target> --dist dist` selects the native archive and wheel, then checks their contents and CLI behavior. |
| [verify_release_build.sh](verify_release_build.sh) | Uses `gh`, `jq`, `RUN_ID`, and the GitHub Actions checkout identity to download and validate `bundle/` and write `release-notes.md`. |
| [verify_worker_deadline.py](verify_worker_deadline.py) | Provides the worker deadline and recovery check for macOS and Linux distribution verification. |
| [verify_registry.py](verify_registry.py) | `python3 -B -m scripts.verification.verify_registry {testpypi,pypi}` checks the approved bundle against the selected registry and writes a report. |
| [verify_python.py](verify_python.py) | `python3 -B -m scripts.verification.verify_python` installs the local release wheel with uv on Python 3.9–3.15. |

## Python distribution compatibility

Run the harness with Python 3.11+ and uv (CI pins uv 0.14.0). Target Python
interpreters only create isolated installations and probe interpreter/package
identity; the harness and smoke scenarios keep using the harness interpreter.
uv downloads managed CPython interpreters as needed. Network access is required
for uncached interpreters and published packages.

Build a release wheel once (`uvx --from maturin==1.10.2 maturin build --locked
--release --out dist/python`), then run `just test-python`. The verifier selects
the exact current-version wheel for the native target in `dist/python`; it never
builds or falls back to another wheel. To select a different local artifact:

```sh
python3 -B -m scripts.verification.verify_python --wheel /path/to/pysculpt-VERSION-py3-none-PLATFORM.whl
python3 -B -m scripts.verification.verify_python --dist bundle
just test-pypi 0.1.0
```

`just test-pypi VERSION` requires an exact published version, uses the public
PyPI index explicitly, and allows wheels only. There is no implicit latest
version or source-build fallback. Neither recipe publishes anything.

Each of Python 3.9, 3.10, 3.11, 3.12, 3.13, 3.14 and 3.15 gets a fresh venv
without system packages. The verifier checks the actual major/minor interpreter,
venv prefix, installed metadata name and version, and executable location. Local installs
use only the selected wheel, without an index or dependencies; its path and SHA256
are printed. Ambient uv configuration and index/interpreter overrides are ignored.

For every installed executable the existing portable CLI contract scenarios check version
and help, clean structural checks, PSC001 and PSC002, exit codes 0/1/2, JSON
contract/counters, and unchanged source snapshots. These core scenarios do not
skip for missing platform privileges. The final JSON matrix distinguishes PASS,
FAIL and UNSUPPORTED. Missing managed interpreter downloads are UNSUPPORTED;
download/network, installation, identity and scenario errors are FAIL. All rows
are attempted; both FAIL and UNSUPPORTED produce a nonzero overall exit status.
Unsupported host platforms and missing wheels are reported before installation.

The production `release-artifacts.yml` workflow builds each target payload once
and requires native archive, binary equivalence, resource, and full regression
checks. It also requires all seven Python versions on each of the five targets
against those same wheels. Linux runs the matrix on the host outside the
manylinux build container. Cross-platform results require all five native runners.

The separate `CI / Package validation` workflow skips recognized prose-only PR
changes and otherwise defaults to reduced validation. Reduced mode builds the
Linux x86_64 release-format wheel and checks two representative versions,
Python 3.9 and 3.15. The `build-all-wheels` label selects full validation across
all five targets and all seven Python versions. Manual dispatch offers the same
two modes. New commits and changes to `build-all-wheels` supersede validation
for the same PR. Other PRs, manual dispatches, and release workflows run
independently. See the [CI guide](../ci/README.md#package-validation).

## Approved registry verification

Both verification jobs run on Linux x86_64 with read-only permissions. They
validate the approved manifest's source ref, commit, version, build run, publisher
run and wheel hashes. The manifest travels with the approved wheels under an
immutable workflow artifact ID. Production verification receives the ID from the
successful production publication job, including on a failed-job rerun. The
hosted verifier requires one canonical positive decimal artifact ID in the
downloader's safe integer range. Historical local inventory checks can use a
retained bundle and the registry helper directly.

The verifier uses the version-specific JSON API and the project's Simple JSON API
on the selected registry. Both must show the exact approved five wheels with
matching advertised SHA256 hashes and direct download URLs. The Simple API
inventory selects wheels and source distributions by normalized project name
and PEP 440 version. The approved filenames still have to match exactly. The
release rejects unexpected and duplicate files, ambiguous metadata, yanked
entries, mismatched identities and unsafe URLs. Downloads use only the matching registry's Python Hosted file domain.
Requests reject redirects before following them. Metadata is capped at 4 MiB per
response and wheel downloads at 100 MiB per file. Requests have a 30-second
socket timeout. Missing files and selected transient transport or HTTP errors
can retry up to 12 times at 15-second intervals between observations.
Incomplete responses, including premature EOF with a declared Content-Length,
can retry after partial bytes are discarded. Complete-response checksum
mismatches and TLS certificate or hostname failures are terminal. The
verifier has a 14-minute TestPyPI deadline and a 24-minute PyPI deadline,
including installations.

The verifier downloads every wheel through the validated Simple API links and
hashes the bytes against the approved manifest. Its exact Linux x86_64 wheel is
installed directly from disk into fresh environments with indexes and dependency
resolution disabled. TestPyPI checks Python 3.12. Production checks every minor
from Python 3.9 through 3.15. uv may download an interpreter. An unavailable
minor appears as UNSUPPORTED and blocks the release draft. The existing
cross-platform release build checks still exercise every wheel.

The verifier writes a Markdown job summary and `registry-verification.json`
with identities, expected and observed inventories, advertised and downloaded
checksum results, propagation attempts, installation and CLI results, verifier
duration and the failure reason. Report artifacts are retained for 30 days.
A runner or checkout failure can prevent the verifier from generating a report.
See the [release recovery guide](../release/README.md#publication-recovery).

## Source syntax compatibility

Rust's `tests/python_syntax.rs` consumes version-specific fixture text directly;
target CPython interpreters never execute or compile those fixtures. The pinned
`ruff_python_parser` 0.0.23 `UnsupportedSyntaxErrorKind::changed_version` and its
inline fixtures define the contract, with `PythonVersion::latest()` unchanged.
This verifies parser/analyzer support, not runtime semantics, typing, or all
features of a Python release. Run `cargo test --locked --test python_syntax`.

| Version | Focused syntax coverage |
| --- | --- |
| 3.9 | Relaxed decorators, parenthesized context managers, unpacked loop iterables |
| 3.10 | Mapping/sequence/class/or match patterns and guards |
| 3.11 | Exception groups, starred annotations and subscripts |
| 3.12 | Type aliases/parameters and quote reuse in f-strings |
| 3.13 | Type parameter defaults, including variadic defaults |
| 3.14 | Template strings and unparenthesized exception tuples |
| 3.15 | Lazy imports, unpacking comprehensions and unary-plus patterns |

Existing `engine.rs` covered basic match statements and PEP 695 aliases/generic
functions; its template strings exercised resource limits. The focused fixtures
add successful analysis/category/range checks for the gaps above, plus malformed
modern syntax rejection. Python 3.15 coverage follows the pinned parser contract
and will need review when the parser is upgraded; it is not a promise about a
future CPython grammar.

Distribution checks invoke the public [acceptance suites](../../tests/acceptance/README.md)
against packaged binaries. All verification dependencies must be tracked and
available in a clean checkout.
