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

Build with Rust 1.98.0 or later. Keep the parser pins and lockfile consistent.
Read docs/ARCHITECTURE.md and docs/RULES.md before changing analysis;
docs/references/STYLEGUIDE.md is normative for structural categories and defaults.
Keep rendering, CLI arguments, configuration and filesystem traversal outside the
core library. Do not execute analyzed Python or add source rewriting.

For changes, explain the behavior and add focused regression coverage. Run:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo build --locked --release
cargo +1.98.0 test --locked --all-features
cargo +1.98.0 build --locked --release
python3 -B tests/acceptance/cli_contract.py ./target/release/pysculpt -v
python3 -B tests/acceptance/pyproject_init.py ./target/release/pysculpt -v
```

Optionally, use Just as a local command runner. Run `just` or
`just --list` to see recipes grouped by build and quality. Recipes run
from the repository root, including when invoked from a subdirectory.
`just quality` runs the first four checks above without modifying source files;
`just test-tooling` runs the Python tooling regression tests;
`just test-msrv` reads the Rust version from `Cargo.toml`. The MSRV release build
and Python contract suites remain separate checks. `just build`, `just check`,
`just test-cli` and `just doc` provide focused development commands; `just fmt`
explicitly formats source files. Forward CLI arguments with, for example,
`just run --help` or `just run-release check "path with spaces/example.py"`.
Just is not required to build or install pysculpt; direct Cargo commands and CI
remain unchanged.

The Python contract suite requires Python 3.11+. On Windows use the `.exe` path.
Independent Python acceptance scripts live in [tests/acceptance/](tests/acceptance/README.md); preserve their
expectations and report explicit platform skips. Permission-mode tests are POSIX
only; Windows symlink creation may require Developer Mode or elevated privileges.

Do not treat passing local checks as evidence of unexecuted platform jobs.
Release publication requires a separate owner decision; the artifact workflow
only prepares downloadable CI artifacts.
