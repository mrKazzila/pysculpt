# Just recipes

## Purpose

Just provides the repository-root interface for common build and quality commands. The root `justfile` imports these recipe files.

## Contents

| File | Recipes |
| --- | --- |
| [main.just](main.just) | Imports build, quality, and hook recipes. |
| [build.just](build.just) | Rust builds, runs, and documentation. |
| [quality.just](quality.just) | Rust and Python checks, workflow and dependency audits, and wheel compatibility matrices. |
| [hooks.just](hooks.just) | Install, remove, and inspect the repository Git hooks. |

## Usage

With Just, Rust and Cargo installed, run `just --list`, `just build-release`, or `just quality` from the repository root or a subdirectory. `just quality` checks formatting, runs Clippy and Rust tests, then builds the release binary. `just test-tooling` requires Python 3.11+ and runs the Python tooling tests separately.

`just test-msrv` tests and builds using the version in `Cargo.toml`.
See [contributing](../CONTRIBUTING.md#github-actions) for CI audit recipes and
their tool versions.

With Python 3.11+ and uv, `just test-python` verifies the native local release
wheel in `dist/python` across Python 3.9–3.15. `just test-pypi VERSION` verifies
an exact published version on that same matrix. Neither recipe builds a wheel.
See [release verification](../scripts/verification/README.md) for wheel selection,
interpreter isolation, syntax fixtures, and failure reporting.

Run `just hooks-install` to link the hooks in `.github/hooks` into this checkout,
`just hooks-status` to see which hooks Git uses, or `just hooks-uninstall` to
remove those links. Installation refuses to overwrite
existing hooks or a configured `core.hooksPath`. The pre-commit hook checks staged
whitespace and Rust formatting; the pre-push hook checks changed Rust code with
Clippy and tests, and runs tooling tests for relevant Python changes. Formatting
uses the working tree, so the hook asks you to stage or stash unstaged edits to
staged Rust files first. CI remains the authoritative check for shared branches.

`just test-acceptance` runs portable release contracts; pass a binary path on
Windows (including `.exe`). `just test-acceptance-posix` runs the POSIX suites.
Both require an existing release build. See [acceptance tests](../tests/acceptance/README.md).
