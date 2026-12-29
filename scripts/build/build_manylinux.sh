#!/usr/bin/env bash
set -euo pipefail

target=$1
arch=$2
mode=${3:-release}
case "$arch" in
    aarch64) digest=daedec8eee37001857cff8e048a301ccb6b70ac8e3c7200b6c431a8748028e96 ;;
    x86_64) digest=a68affc83eb85ea2d53c3ae9a72166148da53633b0a0e78b09b4ada08d958f5e ;;
    *) echo "Unsupported manylinux architecture: $arch" >&2; exit 1 ;;
esac
image="quay.io/pypa/manylinux_2_28_${arch}@sha256:$digest"
mkdir -p dist
docker pull "$image"
docker image inspect --format '{{join .RepoDigests " "}}' "$image"
docker run --rm -e TARGET="$target" -e MODE="$mode" -v "$PWD:/io" -w /io "$image" bash -ec '
    export PATH="/opt/python/cp312-cp312/bin:$HOME/.cargo/bin:$PATH"
    git config --global --add safe.directory /io
    if ! command -v rustup >/dev/null; then
        curl --proto "=https" --tlsv1.2 -fsSLo /tmp/rustup-init.sh https://sh.rustup.rs
        sh /tmp/rustup-init.sh -y --profile minimal --default-toolchain none
    fi
    bash scripts/build/build_release_target.sh "$TARGET" "$MODE"
'
