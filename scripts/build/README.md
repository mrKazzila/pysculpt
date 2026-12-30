# Release builds

## Purpose

These scripts build target-specific native archives and Python wheels for release jobs. Run them from the repository root.

## Contents

| Script | Responsibility |
| --- | --- |
| [build_release_target.sh](build_release_target.sh) | Test and build one target, package it, then verify its artifacts. |
| [build_manylinux.sh](build_manylinux.sh) | Run the target build inside a pinned manylinux container. |

## Usage

For a local Rust release binary, use `just build-release`. The release scripts require Bash, Python 3.11+, Rustup, Cargo, and pip; the manylinux driver also requires Docker and network access. They install toolchains and maturin, build into `target/` and `dist/`, and run distribution checks.

From the repository root, use `bash scripts/build/build_release_target.sh <Rust-target-triple>` on its native runner. For Linux release artifacts, use `bash scripts/build/build_manylinux.sh <Rust-target-triple> <x86_64|aarch64>` on a Docker host. Supported triples are defined in [package_release.py](../release/package_release.py); the scripts are intended for the release CI runners.

For package validation, append `--wheel-only` to either build command. This
uses the same pinned compiler, maturin flags, and manylinux image and writes
the wheel to `dist/python`. Run `just validate-package` on the native target
to verify its metadata and isolated installation.

## Rust compiler policy

MSRV quality checks resolve the compatibility floor from `Cargo.toml` through
`scripts/ci/msrv.py`. Stable CI uses the current stable compiler. Release
artifacts use the independently pinned Rust **1.98.0** compiler in
`build_release_target.sh`, selected with `RUSTUP_TOOLCHAIN` for Cargo and maturin.
Both native runners and the pinned manylinux containers call that same script.
Changing MSRV does not change the release compiler; updating the release pin
requires a separate explicit decision and release verification.
