# Changelog

## 0.1.0 — Unreleased

- Read-only Python structural linting with PSC001 and PSC002, including nested
  classes and recognized Enums, powered by pinned Ruff parser crates.
- Typed built-in and configurable canonical orders, rule selection, exclusions,
  deterministic text diagnostics and configuration discovery.
- Version 1 JSON diagnostic contract and rules, explain and init commands.
- Explicit pyproject initialization with append-only preparation, validation,
  permission preservation and atomic replacement; both init formats support stdout.
- Isolated parser subprocess with execution and memory budgets, and recovery
  after worker failure.
- Shell completion generation and per-user installation.
- Platform-specific PyPI wheels and native GitHub Release archives with
  SHA-256 checksums.
