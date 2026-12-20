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
[doc('Verify the local release wheel on Python 3.9 through 3.15 (Python 3.11+ harness and uv required)')]
test-python:
    python3 -B -m scripts.verification.verify_python

[group('quality')]
[doc('Verify an explicit published PyPI version on Python 3.9 through 3.15')]
[positional-arguments]
test-pypi version:
    python3 -B -m scripts.verification.verify_python --pypi "$1"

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

[group('quality')]
[doc('Run portable acceptance checks against an existing release binary (Python 3.11+)')]
test-acceptance binary='target/release/pysculpt':
    python3 -B tests/acceptance/cli_contract.py {{quote(binary)}} -v
    python3 -B tests/acceptance/pyproject_init.py {{quote(binary)}} -v

[group('quality')]
[doc('Run POSIX acceptance checks against target/release/pysculpt')]
test-acceptance-posix:
    python3 -B tests/acceptance/release_edges.py -v
    python3 -B tests/acceptance/declaration_order.py target/release/pysculpt
    python3 -B tests/acceptance/configuration.py target/release/pysculpt
    python3 -B tests/acceptance/configuration_matrix.py target/release/pysculpt
    python3 -B tests/acceptance/discovery_and_ordering.py target/release/pysculpt
