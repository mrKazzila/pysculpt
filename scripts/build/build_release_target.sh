#!/usr/bin/env bash
# Run on a native runner, inside manylinux_2_28 for GNU/Linux.
set -euo pipefail

target=$1
export MACOSX_DEPLOYMENT_TARGET=11.0
msrv=$(python -B scripts/ci/msrv.py)
rustup toolchain install "$msrv" --profile minimal --target "$target"
export RUSTUP_TOOLCHAIN="$msrv"
rustc --version --verbose
if [[ "$target" == *-linux-gnu ]]; then
    python -m pip install 'maturin[patchelf]==1.10.2'
else
    python -m pip install 'maturin==1.10.2'
fi

cargo test --locked --all-features --target "$target"
cargo build --locked --release --target "$target"
maturin_args=(build --locked --release --target "$target" --out dist/python)
if [[ "$target" == *-linux-gnu ]]; then
    maturin_args+=(--compatibility manylinux_2_28 --auditwheel check)
fi
maturin "${maturin_args[@]}"
python scripts/release/package_release.py --target "$target" --out dist/native
python -B -m scripts.verification.verify_distribution "$target" --dist dist
