[group('quality')]
[doc('Check all targets and features')]
check:
    cargo check --locked --all-targets --all-features

[group('quality')]
[doc('Format Rust source files')]
fmt:
    cargo fmt --all

[group('quality')]
[doc('Verify Rust formatting without changing source files')]
fmt-check:
    cargo fmt --all -- --check

[group('quality')]
[doc('Run Clippy for all targets and features with warnings denied')]
lint:
    cargo clippy --locked --all-targets --all-features -- -D warnings

[group('quality')]
[doc('Run tests with all features')]
test:
    cargo test --locked --all-features

[group('quality')]
[doc('Run Python tooling regression tests')]
test-tooling:
    python3 -B -m unittest discover -s tests/tooling -p 'test_*.py'

[group('quality')]
[doc('Run CLI integration tests')]
test-cli:
    cargo test --locked --test cli

[group('quality')]
[doc('Run all-feature tests with the MSRV declared in Cargo.toml')]
test-msrv:
    #!/bin/sh
    set -eu
    msrv=$(sed -n 's/^rust-version = "\([^"]*\)".*/\1/p' Cargo.toml)
    # Rustup needs a patch version even when Cargo declares only major.minor.
    case "$msrv" in
        '') echo 'Missing rust-version in Cargo.toml' >&2; exit 1 ;;
        *.*.*) ;;
        *) msrv="$msrv.0" ;;
    esac
    cargo +"$msrv" test --locked --all-features

[group('quality')]
[doc('Verify formatting, run Clippy and tests, and build the release binary')]
quality: fmt-check lint test build-release
