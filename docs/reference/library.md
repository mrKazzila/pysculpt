---
title: Rust analysis library
description: Use pysculpt's typed Rust analysis and validation API without CLI configuration, filesystem traversal, or output rendering.
---

# Rust analysis library

The package provides a Rust library as well as a CLI. The library separates
parsing and classification from order validation. It does not read CLI arguments,
discover files, load TOML, or render diagnostics.

```rust
use pysculpt::{CanonicalOrder, analyze, validate};

fn main() -> Result<(), pysculpt::ProcessingError> {
    let source = b"class Service:\n    def run(self): pass\n";
    let module = analyze("service.py", source)?;
    let violations = validate(&module, &CanonicalOrder::default());
    assert!(violations.is_empty());
    Ok(())
}
```

`analyze(module_name, source)` returns a `Scope<ModuleCategory>` or a
`ProcessingError`. The scope model contains elements and nested class scopes.
Elements retain their optional category and name, source and diagnostic byte
ranges, and overload constituent ranges. `Span` is a half-open range of original
UTF-8 byte offsets, including an optional BOM.

`validate(&module, &order)` returns typed `Violation::PSC001` or
`Violation::PSC002` conflicts. Each conflict borrows the scope, offending element,
and preceding witness. It checks both scopes; CLI rule filtering is outside the
library. Source `# pysculpt: noqa` directives and configured per-file ignores
are CLI filters; direct library calls return the structural conflicts without
applying these suppressions.

`CanonicalOrder` contains independent `Order<ModuleCategory>` and
`Order<ClassCategory>` values. Use `Order::from_groups` for complete custom
category lists; errors distinguish empty groups, duplicate categories, and missing
categories. Each category exposes `ALL` and `key()`. `Order::priority` returns
the group's zero-based rank. See the [architecture](../ARCHITECTURE.md) for invariants.

## Isolation and limits

Library calls enforce source and lexical complexity limits before AST construction.
They run in the caller's process. They do **not** have the CLI worker's time or
memory isolation; callers needing those controls must supply them. See
[resource limits](../RULES.md#supported-syntax-and-resource-limits).

Generate symbol documentation locally with `cargo doc --no-deps`. The source of
the public API is [src/lib.rs](https://github.com/mrKazzila/pysculpt/blob/main/src/lib.rs),
[src/model.rs](https://github.com/mrKazzila/pysculpt/blob/main/src/model.rs), and
[src/order.rs](https://github.com/mrKazzila/pysculpt/blob/main/src/order.rs).
Building from source requires the Rust version in `Cargo.toml` or later. This page
does not imply that a crates.io distribution is available.
