# Contributing

Build with Rust 1.98.0 or later. Keep the parser pins and lockfile consistent.
Read docs/ARCHITECTURE.md and docs/RULES.md before changing analysis;
docs/references/STYLEGUIDE.md is normative for structural categories and defaults.
Keep rendering, CLI arguments, configuration and filesystem traversal outside the
core library. Do not execute analyzed Python or add source rewriting.

For changes, explain the behavior and add focused regression coverage. Run:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo build --locked --release
cargo +1.98.0 test --locked --all-features
cargo +1.98.0 build --locked --release
python3 -B demo/m4_regression.py ./target/release/pysculpt -v
python3 -B demo/m4_pyproject.py ./target/release/pysculpt -v
```

The Python contract suite requires Python 3.11+. On Windows use the `.exe` path.
Historical acceptance scripts and their usage are recorded in docs/qa; preserve
expectations and report explicit platform skips. Permission-mode tests are POSIX
only; Windows symlink creation may require Developer Mode or elevated privileges.

Do not treat passing local checks as evidence of unexecuted platform jobs.
Release publication requires a separate owner decision; the artifact workflow
only prepares downloadable CI artifacts.
