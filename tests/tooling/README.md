# Tooling tests

## Purpose

These offline Python regression tests cover CI reports, release preparation and distribution verification. Run them from the repository root.

## Contents

| Test file | Coverage |
| --- | --- |
| [test_coverage.py](test_coverage.py) | LLVM summary totals, unavailable metrics, and strict profile integrity with optional LLVM tools. |
| [test_docs_links.py](test_docs_links.py) | External failure and deadline handling, PR trigger policy, and public-address restrictions. Optional Lychee cases cover fragments and missing file targets. |
| [test_package_ci.py](test_package_ci.py) | Package scope, label and dispatch modes, exact targets and wheel metadata, workflow concurrency and boundaries, and production rejection of PR run identities. |
| [test_benchmark_reporting.py](test_benchmark_reporting.py) | Shared report labels, error details, missing locations, escaping and rendering bounds. |
| [test_publisher_compat.py](test_publisher_compat.py) | Real v1/v2 producer wire fixtures, explicit skips, error statuses, malformed records and artifact/identity checks. |
| [test_benchmark_cache.py](test_benchmark_cache.py) | Corpus pack round trips, corruption and revision fallback, exact binary identity, conservative skip decisions, processing-error multisets and cache trust contracts. |
| [test_cache_report.py](test_cache_report.py) | Cache Markdown/JSON reports, full revisions, lookup and save distinctions, invalid recovery, unavailable measurements, escaping, failed preparation and Node.js 24 action pins. |
| [test_ci.py](test_ci.py) | Strict mandatory gate, independent macOS workflow, release dependencies, shared platform coverage, comparison and publisher. |
| [test_release.py](test_release.py) | Version parsing, changelog sections, metadata, and release notes. |
| [test_verify_distribution.py](test_verify_distribution.py) | Platform selection, bundle validation, and error paths. |
| [test_verify_python.py](test_verify_python.py) | Interpreter isolation, exact version selection, and complete matrix failure reporting. |
| [test_release_retry.py](test_release_retry.py) | Trusted run/job identities, conservative allocation evidence, selective recovery, duplicate/stale events and the shared attempt budget. |
| [test_verify_registry.py](test_verify_registry.py) | Exact registry inventory and bytes, HTTP trust and retry handling, deadlines, report status, and isolated installation identity. |
| [test_workflow_timeouts.py](test_workflow_timeouts.py) | Runner timeout coverage, reusable caller syntax, Check All, CI concurrency, and release recovery constraints. |
| [test_testpypi.py](test_testpypi.py) | Mandatory TestPyPI, release gate and privilege constraints, artifact identity and staging reconciliation. |

## Usage

With Python 3.11+, install the pinned registry parser from
[requirements-registry.txt](../../scripts/verification/requirements-registry.txt)
in your development environment, then run `just test-tooling` from the
repository root. The direct command is
`python3 -B -m unittest discover -s tests/tooling -p 'test_*.py'`. Tests use
offline fixtures and mocks.
