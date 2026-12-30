#!/bin/sh
# Shared CI entry point; run from the repository root with Python 3.12 and Rust.
set -eu

python3 -m venv .venv-docs
.venv-docs/bin/python -m pip install --require-hashes --only-binary=:all: -r scripts/docs/requirements.txt
cargo +stable build --locked
.venv-docs/bin/python scripts/docs/check_examples.py target/debug/pysculpt
.venv-docs/bin/zensical build --clean --strict
.venv-docs/bin/python scripts/docs/check_site.py
