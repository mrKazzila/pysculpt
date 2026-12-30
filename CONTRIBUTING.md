# Contributing

## Contribution policy

AI-assisted contributions are welcome. You are responsible for the code and
claims you submit. Independently reproduce bugs before reporting them. Disclose
substantial AI assistance in your pull request. Understand, review, and
independently validate your changes.

Keep each pull request focused on one problem and include relevant regression
tests for bug fixes. Discuss significant architectural changes, automated audits,
and coordinated or automated PR series with the maintainer and obtain approval
before proceeding. Minor documentation corrections can go directly to a PR.

The maintainer may prioritize actual user-facing problems and decline changes
outside the project scope. Unsolicited mass-generated reports and pull requests
may be closed without review. Repeated abuse may lead to contribution restrictions.

## Technical requirements

Use the minimum Rust version declared in Cargo.toml or a newer toolchain. Keep the parser pins and lockfile consistent.
Read docs/ARCHITECTURE.md and docs/RULES.md before changing analysis;
docs/references/STYLEGUIDE.md is normative for structural categories and defaults.
Keep rendering, CLI arguments, configuration and filesystem traversal outside the
core library. Do not execute analyzed Python or add source rewriting.

For changes, explain the behavior and add focused regression coverage. Install
the pinned registry parser in your Python environment for the
[tooling tests](tests/tooling/README.md#usage). Run the following checks.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo build --locked --release
msrv=$(python3 -B scripts/ci/msrv.py)
cargo +"$msrv" test --locked --all-features
cargo +"$msrv" build --locked --release
python3 -B -m unittest discover -s tests/tooling -p 'test_*.py'
python3 -B tests/acceptance/cli_contract.py ./target/release/pysculpt -v
python3 -B tests/acceptance/pyproject_init.py ./target/release/pysculpt -v
```

Optionally, use Just as a local command runner. Run `just` or
`just --list` to see recipes grouped by build and quality. Recipes run
from the repository root, including when invoked from a subdirectory.
`just quality` runs the first four checks above without modifying source files;
`just test-tooling` runs the Python tooling regression tests;
`just test-msrv` uses the declared Rust version for tests and a release build.
The Python contract suites remain separate checks. `just build`, `just check`,
`just test-cli` and `just doc` provide focused development commands; `just fmt`
explicitly formats source files. Forward CLI arguments with, for example,
`just run --help` or `just run-release check "path with spaces/example.py"`.
You can build, install, and run CI checks without Just.

The Python contract suite requires Python 3.11+. On Windows use the `.exe` path.
Independent Python acceptance scripts live in [tests/acceptance/](tests/acceptance/README.md); preserve their
expectations and report explicit platform skips. Permission-mode tests are POSIX
only; Windows symlink creation may require Developer Mode or elevated privileges.

Do not treat passing local checks as evidence of unexecuted platform jobs.
Release publication requires a separate owner decision; the artifact workflow
only prepares downloadable CI artifacts.

## GitHub Actions

`CI / Checks` runs on pull requests to `main`, pushes to `main`, and manual
dispatches. Required jobs are formatting and Clippy, Linux and Windows tests,
MSRV, Python tooling and documentation, workflow security, and dependency audit. `Check All` fails
if any mandatory job fails, is cancelled, or is unexpectedly skipped.

`CI / macOS` runs separately on the same events using `macos-15`. Its failures
and cancellations remain visible but do not affect `Check All`. macOS-specific
regressions may reach `main`, but must not pass the release quality gates:
release artifact builds require successful reusable calls to both `CI / Checks`
and `CI / macOS`. BASE vs HEAD comparison remains non-blocking and is not a
release prerequisite.
Locally, run `just check-workflows audit-workflows audit-dependencies check-dependencies`
with actionlint 1.7.12, zizmor 1.33.1, cargo-deny 0.22.3, and cargo-shear 1.14.1.
Zizmor runs its standard offline audits. The reusable release calls keep the
same-commit `./.github/workflows/…` syntax understood by actionlint. Cargo Deny
rejects unapproved licenses and sources and surfaces semver-incompatible
transitive duplicates for review.

After a standalone pull request run has reported `Check All`, configure the
ruleset targeting `main` to **Require status checks to pass**. Select
**Check All** from GitHub Actions. Keep existing protection in place until the
new check is selectable, then remove superseded required CI contexts. Apply the
same migration to classic branch protection if it is in use. Confirm a fresh
PR reports the direct `Check All` check before making it the sole required CI
context. The reusable release caller and the optional comparison have separate
check identities. Do not require `CI / macOS`, its `Test (macOS)` check, or the
comparison checks in the `main` ruleset; requiring them would restore the runner
availability block. Keep the GitHub Actions source restriction for `Check All`.

GitHub-hosted runners may queue or become unavailable, especially macOS. A
cancelled or unavailable runner is not evidence that tests passed. In Actions,
open the affected run and choose **Re-run failed jobs** (or **Re-run all jobs**)
after capacity returns. With the CLI, use `gh run rerun RUN_ID --failed`; use
`gh run rerun RUN_ID` to retry the entire run. Retry the separate macOS run for
PR coverage and the parent release artifact run for release validation. A new
PR commit cancels outdated standalone macOS PR runs; reusable release calls
have separate concurrency groups and cannot be cancelled by those PR runs.
A manual artifact build on a branch prepares CI artifacts only; it neither
publishes to PyPI nor creates a GitHub Release.

Release builds also have [conservative runner allocation recovery](scripts/ci/README.md#release-runner-recovery)
with a shared three-attempt limit. Ordinary compilation/test failures remain
blocking. The manual tagged publisher requires successful TestPyPI publication
and verification before the production environment approval. The GitHub draft
requires successful production PyPI verification. See the [release sequence and
recovery guide](scripts/release/README.md#publication-sequence) and the [job timeout
policy](scripts/ci/README.md#job-execution-timeouts).

`CI / Compare with main` builds the exact PR base and head independently on Linux
and uploads observation-only results. The [comparison tooling](scripts/ci/)
includes the corpus revisions and methodology. Once the publisher workflow is
on the default branch, GitHub can run it after completed comparisons, including
fork PRs approved to run by repository policy. The comment reports data supplied
by the PR workflow. The comparison and its publisher stay outside the required
gate. Comparison PRs restore benchmark caches but never publish them. Maintainers
can run `CI / Prepare benchmark cache` on `main` to populate exact BASE binaries,
Cargo downloads, and pinned corpus objects. This manual workflow avoids an extra
build on every main push until hosted measurements establish the net benefit.
Documentation-only comparisons may skip; apply `benchmark-force` to force a run.
See the [cache and measurement policy](scripts/ci/README.md#benchmark-cache-policy).

Three independent workflows report coverage, documentation links, and
pre-release package validation. They have separate check identities and sit
outside Check All and release publication.

- **CI / Coverage** runs on PRs and pushes to `main` and on manual dispatch.
  It reports LLVM line and region coverage for Rust tests and the portable
  CLI acceptance suites, plus direct parser worker execution and strict profile
  integrity checks. Run `just coverage` locally.
- **Docs / Check links** checks internal links offline on every PR to `main`.
  It scans external links on relevant documentation PRs, weekly, and on manual
  dispatch. External failures and incomplete scans are advisory on PRs and
  fail scheduled and manual runs. Run `just check-links` offline and
  `just check-links-external` online.
- **CI / Package validation** runs on PRs to `main` and on manual dispatch.
  Reduced mode checks the Linux x86_64 wheel on Python 3.9 and 3.15. Recognized
  prose-only changes skip builders. Apply `build-all-wheels` or enable the full
  dispatch input to check all five targets on Python 3.9 through 3.15. New
  commits and changes to that label cancel superseded validation for the same
  PR. Run `just validate-package` against a locally built release-format wheel.

See the [quality and package CI guide](scripts/ci/README.md#coverage-links-and-package-validation)
for tool versions, artifacts, and failure triage.

If enabling Renovate, install the GitHub App for this repository and check for
overlapping dependency-update bots first. Enable GitHub vulnerability alerts to
use Renovate's separate security update path. Review grouped weekly PRs normally.
Validate configuration changes with
`npx --yes --package renovate@45.54.3 -- renovate-config-validator --strict .github/renovate.json5`.

## Documentation

The public [documentation site](https://mrkazzila.github.io/pysculpt/) uses Zensical.
See [documentation authoring](scripts/docs/README.md) for the isolated dependency
environment, preview, build, and validation commands. Keep examples aligned with
the implementation and update existing reference pages instead of duplicating them.
Documentation dependencies are not application or Python package dependencies.
