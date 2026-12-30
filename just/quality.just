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
[doc('Run all-feature tests and build with the MSRV declared in Cargo.toml')]
test-msrv:
    #!/bin/sh
    set -eu
    msrv=$(python3 -B scripts/ci/msrv.py)
    cargo +"$msrv" test --locked --all-features
    cargo +"$msrv" build --locked --release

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

[group('quality')]
[doc('Run focused benchmark infrastructure regression checks')]
test-benchmark-tooling:
    python3 -B -m unittest discover -s tests/tooling -p 'test_benchmark_cache.py'
    python3 -B -m unittest discover -s tests/tooling -p 'test_ci.py'



[group('quality')]
[doc('Validate GitHub Actions workflows with actionlint')]
check-workflows:
    actionlint

[group('quality')]
[doc('Audit GitHub Actions workflow security with zizmor')]
audit-workflows:
    zizmor --offline .

[group('quality')]
[doc('Check locked Rust dependencies against dependency policy')]
audit-dependencies:
    cargo deny --locked --all-features check

[group('quality')]
[doc('Detect unused Rust dependencies')]
check-dependencies:
    cargo shear --deny-warnings

[group('quality')]
[doc('Generate local Rust coverage reports with cargo-llvm-cov and the portable CLI suites')]
coverage:
    bash scripts/ci/coverage.sh

[group('quality')]
[doc('Check tracked public Markdown links and headings offline with Lychee')]
check-links:
    python3 -B scripts/ci/check_links.py

[group('quality')]
[doc('Check public HTTP(S) links in tracked Markdown')]
check-links-external:
    python3 -B scripts/ci/check_links.py --external

[group('quality')]
[doc('Verify a built native release wheel on the minimum and maximum supported Python versions')]
validate-package dist='dist':
    python3 -B -m scripts.ci.verify_package --dist {{quote(dist)}}
