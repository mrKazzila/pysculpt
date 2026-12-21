# Changelog

## 0.2.0 — 2026-12-21

### Features

- Add `pysculpt check --quiet` (`-q`) to group text diagnostics by file and scope.
  Clean checks are silent, and processing errors still go to stderr.
- Cache successful checks by default when private storage is available.
  Use `--no-cache` to bypass it, `--cache-dir DIR` to choose a location, and
  `pysculpt clean` to clear results. Source, path, effective rules and order,
  executable, and cache format changes invalidate affected results.

### Performance

- A warm hit skips parsing and structural analysis after the source has been
  read. Clean results share a bounded index, with new entries batched at the
  end of the run and no index rewrite when a warm run adds no keys.

### Compatibility and maintenance

- Support private cache initialization on Windows. The default text reporter,
  JSON schema version 1, and check exit codes remain compatible.
- Document Python wheel and source-syntax support separately. Add wheel
  installation checks for Python 3.9–3.15 and focused syntax fixtures.
- Expand regression coverage for cache safety, diagnostics, resource limits,
  and declaration analysis. Organize CLI acceptance tests and add developer
  recipes for build and quality checks.

**Full changelog:** https://github.com/mrKazzila/pysculpt/compare/v0.1.0...v0.2.0

## 0.1.0 — 2026-12-16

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
