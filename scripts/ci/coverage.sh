#!/usr/bin/env bash
set -euo pipefail

# Keep instrumented objects and raw profiles away from regular Cargo builds.
export CARGO_TARGET_DIR="$PWD/target/coverage-build"
# Child workers need separate profiles and are sometimes terminated by tests.
export LLVM_PROFILE_FILE_NAME='pysculpt-%p.profraw'
coverage_env=$(cargo llvm-cov show-env --sh)
eval "$coverage_env"
cargo llvm-cov clean --workspace

report=target/coverage
rm -rf "$report" "$CARGO_TARGET_DIR/raw" "$CARGO_TARGET_DIR/expected-loss"
mkdir -p "$CARGO_TARGET_DIR/raw" "$CARGO_TARGET_DIR/expected-loss"
export LLVM_PROFILE_FILE="$CARGO_TARGET_DIR/raw/pysculpt-%p.profraw"

cargo test --locked --all-features
cargo build --locked --all-features --bin pysculpt
binary="$CARGO_TARGET_DIR/debug/pysculpt"
if [[ "${OS:-}" == Windows_NT ]]; then binary="$binary.exe"; fi
python3 -B tests/acceptance/cli_contract.py "$binary"
PYSCULPT_COVERAGE_FSIZE_PROFILE="$CARGO_TARGET_DIR/expected-loss/init-fsize.profraw" \
    python3 -B tests/acceptance/pyproject_init.py "$binary"
LLVM_PROFILE_FILE="$CARGO_TARGET_DIR/raw/parser-worker-%p.profraw" \
    python3 -B scripts/ci/coverage_worker.py "$binary"

profdata=${LLVM_PROFDATA:-"$(rustc --print target-libdir)/../bin/llvm-profdata"}
status=0
python3 -B -m scripts.ci.coverage_profiles "$profdata" "$CARGO_TARGET_DIR" "$binary" "$report" || status=$?
if [[ -f "$report/summary.md" ]]; then
    tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}" < "$report/summary.md"
fi
exit "$status"
