#!/usr/bin/env bash
set -euo pipefail

# Keep instrumented objects and raw profiles away from regular Cargo builds.
export CARGO_TARGET_DIR="$PWD/target/coverage-build"
# Child workers need separate profiles and are sometimes terminated by tests.
export LLVM_PROFILE_FILE_NAME='pysculpt-%p.profraw'
coverage_env=$(cargo llvm-cov show-env --sh)
eval "$coverage_env"
cargo llvm-cov clean --workspace

cargo test --locked --all-features
cargo build --locked --all-features --bin pysculpt
binary="$CARGO_TARGET_DIR/debug/pysculpt"
if [[ "${OS:-}" == Windows_NT ]]; then binary="$binary.exe"; fi
python3 -B tests/acceptance/cli_contract.py "$binary"
python3 -B tests/acceptance/pyproject_init.py "$binary"

report=target/coverage
mkdir -p "$report"
cargo llvm-cov report --failure-mode all --object "$binary" --html --output-dir "$report"
cargo llvm-cov report --failure-mode all --object "$binary" --lcov --output-path "$report/lcov.info"
cargo llvm-cov report --failure-mode all --object "$binary" --json --output-path "$report/coverage.json"
python3 -B scripts/ci/coverage_summary.py "$report/coverage.json" | tee "$report/summary.md"
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    tee -a "$GITHUB_STEP_SUMMARY" < "$report/summary.md" > /dev/null
fi
