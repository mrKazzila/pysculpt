# Just recipes

## Purpose

Just provides the repository-root interface for common build and quality commands. The root `justfile` imports these recipe files.

## Contents

| File | Recipes |
| --- | --- |
| [main.just](main.just) | Imports build, quality, and optional personal recipes. |
| [build.just](build.just) | Rust builds, runs, and documentation. |
| [quality.just](quality.just) | Rust checks and tests, plus Python tooling tests. |
| `local.just` (optional, ignored) | Personal release recipes when present. |

## Usage

With Just, Rust and Cargo installed, run `just --list`, `just build-release`, or `just quality` from the repository root or a subdirectory. `just quality` checks formatting, runs Clippy and Rust tests, then builds the release binary. `just test-tooling` requires Python 3.11+ and runs the Python tooling tests separately.

If `local.just` is present, `just release-verify` checks local artifacts. `just release-tag <version>` creates and pushes a tag after confirmation; `just release-publish <version> <build-run-id>` dispatches publication. Those personal recipes require uv and Python 3.12; release actions may also require Git or `gh` access.
