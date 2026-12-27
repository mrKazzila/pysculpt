# Tests

## Purpose

This directory holds Rust integration tests and Python tooling regression tests. Run test commands from the repository root.

Text fixtures under `tests/fixtures/` use LF line endings, enforced by
`.gitattributes` even when Git uses `core.autocrlf=true`. Exact byte-range
assertions and multiline replacements depend on these stable bytes. Tests for
other line endings construct those inputs explicitly, as in `ast_robustness.rs`.

## Contents

| File or directory | Coverage |
| --- | --- |
| [cli.rs](cli.rs) | CLI behavior. |
| [engine.rs](engine.rs) | Analysis engine behavior. |
| [python_syntax.rs](python_syntax.rs) | Python 3.9–3.15 syntax fixtures against the pinned Ruff parser contract. |
| [m2_category_identity.rs](m2_category_identity.rs) | Category identity regression cases. |
| [m4.rs](m4.rs) | M4 regression cases. |
| [style_guide.rs](style_guide.rs) | Style guide rules. |
| [acceptance/](acceptance/README.md) | Independent release-binary black-box checks. |
| [tooling/](tooling/README.md) | Release tooling tests. |

## Usage

With Rust and Cargo installed, run `just test` for the Rust suite or `just test-cli` for the CLI integration test. With Python 3.11+, run `just test-tooling` for the Python tooling tests. These commands do not publish artifacts.
