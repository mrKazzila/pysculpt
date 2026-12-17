# Just recipes

## Purpose

Just provides the repository-root interface for common build and quality commands. The root `justfile` imports these recipe files.

## Contents

| File | Recipes |
| --- | --- |
| [main.just](main.just) | Imports build, quality, and optional personal recipes. |
| [build.just](build.just) | Rust builds, runs, and documentation. |
| [quality.just](quality.just) | Rust checks and tests, plus Python tooling tests. |
| [hooks.just](hooks.just) | Install, remove, and inspect the repository Git hooks. |
| `local.just` (optional, ignored) | Personal release recipes when present. |

## Usage

With Just, Rust and Cargo installed, run `just --list`, `just build-release`, or `just quality` from the repository root or a subdirectory. `just quality` checks formatting, runs Clippy and Rust tests, then builds the release binary. `just test-tooling` requires Python 3.11+ and runs the Python tooling tests separately.

Run `just hooks-install` to link the hooks in `.github/hooks` into this checkout,
`just hooks-status` to see which hooks Git uses, or `just hooks-uninstall` to
remove those links. Installation refuses to overwrite
existing hooks or a configured `core.hooksPath`. The pre-commit hook checks staged
whitespace and Rust formatting; the pre-push hook checks changed Rust code with
Clippy and tests, and runs tooling tests for relevant Python changes. Formatting
uses the working tree, so the hook asks you to stage or stash unstaged edits to
staged Rust files first. CI remains the authoritative check for shared branches.
