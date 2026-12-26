# Release helpers

GitHub Actions runs these Python 3.11+ scripts from the repository root.

| Script | Interface |
| --- | --- |
| [package_release.py](package_release.py) | `--target <Rust-target-triple> --out <directory>` packages a matching built binary. |
| [assemble_release.py](assemble_release.py) | `<bundle> <commit-sha> <source-ref>` validates all five target payloads and writes `SOURCE` and `SHA256SUMS`. |
| [manage.py](manage.py) | `notes <version>` reads [CHANGELOG.md](../../CHANGELOG.md), checks Cargo metadata, and prints release notes. |
| [testpypi.py](testpypi.py) | `python3 -B -m scripts.release.testpypi {toggle,approve,check,prepare,verify}` validates staging configuration and approved artifacts, selects missing staging files, or verifies the staged installation. |

## Publication and optional TestPyPI staging

`publish-pypi.yml` remains manually dispatched against a release tag, with the
exact successful artifact build run ID. It verifies workflow/source identity,
`SOURCE`, the complete `SHA256SUMS` inventory and release notes before approving
any files. Build provenance and all five native wheel acceptance matrices remain
in `release-artifacts.yml`.

The repository variable `TEST_PYPI_ENABLED` is case sensitive:

| Value | Behavior |
| --- | --- |
| Unset or `false` | Staging jobs are skipped; verified artifacts can proceed to existing production approval. |
| `true` | TestPyPI publication and verification must both succeed before production approval. |
| Anything else | Configuration fails and production is blocked. |

The enabled flow is: build → verify approved artifacts → TestPyPI publication →
TestPyPI distribution verification → `pypi` environment approval → PyPI
publication → GitHub draft. Failed, cancelled or unexpectedly skipped staging
jobs block production. The disabled flow retains the existing approval path.
No variable or environment is created by these workflows.

Staging uses the `testpypi` environment, OIDC Trusted Publishing, the existing
SHA-pinned PyPA action and `https://test.pypi.org/legacy/`. The Trusted Publisher
workflow identity stays `publish-pypi.yml`. No account password or persistent
upload token is needed. Production retains the `pypi` environment and its
required approval; the registry toggle cannot bypass that approval.

The approved artifact contains the original five wheels and a source/version/
SHA256 manifest derived from the verified bundle. No source distribution is
currently produced or expected. Staging and production recheck the manifest and
local file hashes. Staging queries the exact TestPyPI version, accepts only
matching existing filenames and hashes, and copies only missing approved files
to the upload directory. Unexpected, duplicate, yanked or conflicting files
block publication. `skip-existing` is not used. If a partial upload fails, rerun
the publication workflow with the same tag and approved build ID after inspecting
the failure; already uploaded matching files are accepted. If another publisher
races an upload, the upload fails for manual inspection. Production duplicate
versions retain the PyPA action's failure behavior.

Verification allows up to 12 inventory observations, 15 seconds apart, for
propagation. It checks every published filename, advertised SHA256, download host
and actual file digest. On Linux x86_64 it downloads the exact version's binary
wheel from TestPyPI's Simple API with no dependencies or unrelated indexes,
checks its approved hash, and installs it into a fresh venv without an index.
Simple API propagation gets up to six attempts, 15 seconds apart. Installed
metadata, CLI version, help and the portable core CLI contract scenarios must
pass. The registry check supplements the existing cross-platform Python 3.9–3.15
matrix. It never replaces those release gates.

## Owner activation checklist

1. Register a [TestPyPI account](https://test.pypi.org/account/register/).
2. Configure a pending or existing Trusted Publisher for `pysculpt`: owner
   `mrKazzila`, repository `pysculpt`, workflow `publish-pypi.yml`, environment
   `testpypi`. TestPyPI configuration is separate from PyPI configuration.
3. Create the GitHub Environment named exactly `testpypi`.
4. Configure deployment restrictions for the intended release tags and any
   required reviewers. Review environment protection availability for the repo.
5. Set repository Actions variable `TEST_PYPI_ENABLED=true` only when ready.
6. During the next explicitly authorized release, validate the first staging
   publication, exact registry inventory, hash checks and Linux smoke test.
7. Confirm production remains blocked until staging succeeds and the existing
   `pypi` environment approval is granted. Keep production approval pending if
   only staging acceptance is intended.

Leave the variable unset or `false` until owner configuration is complete.
See [Trusted Publishing](https://docs.pypi.org/trusted-publishers/using-a-publisher/)
and the [version-specific JSON API](https://docs.pypi.org/api/json/).
