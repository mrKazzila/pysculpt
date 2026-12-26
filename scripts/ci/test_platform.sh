#!/usr/bin/env bash
# Shared stable-toolchain coverage for mandatory Linux/Windows and optional PR macOS.
set -euo pipefail

cargo test --locked --all-features
cargo build --locked --release

binary=target/release/pysculpt
if [[ "$RUNNER_OS" == Windows ]]; then binary="$binary.exe"; fi
python -B tests/acceptance/cli_contract.py "$binary" -v
python -B tests/acceptance/pyproject_init.py "$binary" -v

if [[ "$RUNNER_OS" != Windows ]]; then
    python -B tests/acceptance/release_edges.py -v
    python -B tests/acceptance/declaration_order.py "$binary"
    python -B tests/acceptance/configuration.py "$binary"
    python -B tests/acceptance/configuration_matrix.py "$binary"
    python -B tests/acceptance/discovery_and_ordering.py "$binary"
fi
