#!/usr/bin/env bash
# Run on a native runner, inside manylinux_2_28 for GNU/Linux.
set -euo pipefail

target=$1
mode=${2:-release}
case "$mode" in
    release|--wheel-only) ;;
    *) echo "Unsupported build mode: $mode" >&2; exit 1 ;;
esac
export MACOSX_DEPLOYMENT_TARGET=11.0
release_rust=1.98.0  # Independent release compiler; not the MSRV.
rustup toolchain install "$release_rust" --profile minimal --target "$target"
export RUSTUP_TOOLCHAIN="$release_rust"
rustc --version --verbose
if [[ "$target" == *-linux-gnu ]]; then
    python -m pip install 'maturin[patchelf]==1.10.2'
else
    python -m pip install 'maturin==1.10.2'
fi

if [[ "$mode" == release ]]; then
    cargo test --locked --all-features --target "$target"
    cargo build --locked --release --target "$target"
fi
maturin_args=(build --locked --release --target "$target" --out dist/python)
if [[ "$target" == *-linux-gnu ]]; then
    maturin_args+=(--compatibility manylinux_2_28 --auditwheel check)
fi
maturin "${maturin_args[@]}"
if [[ "$mode" == --wheel-only ]]; then exit 0; fi
python scripts/release/package_release.py --target "$target" --out dist/native
python -B -m scripts.verification.verify_distribution "$target" --dist dist
