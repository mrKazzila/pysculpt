# AGENTS.md

## Project scope

pysculpt is a Rust CLI and library that checks Python declaration order in
classes (PSC001) and modules (PSC002). The checker is read-only: never import,
execute, modify, or type-check analyzed Python. Formatting and source rewriting
require an explicit scope change approved by the maintainer.

## Before editing

Inspect the working tree and relevant code. Preserve unrelated changes; do not
stash, restore, or overwrite them without permission. Keep the change focused
and reuse existing mechanisms.

For upstream contributions, read [CONTRIBUTING.md](CONTRIBUTING.md) before
implementing. Follow its scope and approval policy, and check for duplicate
issues and pull requests.

Read all documents applicable to the change before editing or reviewing:

| Change | Read first |
| --- | --- |
| Parser, classification, name resolution, or structural validation | [Architecture](docs/ARCHITECTURE.md) and [Rules](docs/RULES.md) |
| Categories or canonical order | [Style guide](docs/references/STYLEGUIDE.md) and [examples](docs/references/STYLEGUIDE_EXAMPLES.md), in addition to the analysis documents above |
| CLI, configuration, initialization, or file discovery | [Configuration](docs/CONFIGURATION.md) |
| JSON diagnostics, coordinates, or error reporting | [JSON contract](docs/JSON_OUTPUT.md), [schema](docs/json-schema-v1.json), and [Configuration](docs/CONFIGURATION.md) |
| Workers, resource limits, or isolation | [Architecture](docs/ARCHITECTURE.md) and [Rules](docs/RULES.md) |
| Adding or changing tests | [Tests](tests/README.md) |
| Packaging, distribution, or release tooling | [Installation](docs/INSTALLATION.md) and [Tooling scripts](scripts/README.md) |

## Architecture and invariants

- `src/lib.rs` exposes the analysis API and typed model. Keep the library
  independent of CLI arguments, TOML, filesystem traversal, and rendering.
  Parse once; validate the resulting model against the selected order.
- In `src/bindings.rs`, `src/classify.rs`, and `src/recognition.rs`, reason from
  supported syntax and known bindings. Preserve uncertainty rather than guessing
  runtime types or semantic roles from naming conventions.
- `src/order.rs` validates declaration order. Preserve the documented scope
  boundaries, equal-priority behavior, and diagnostic witness selection.
- The CLI's `src/runner.rs` and worker modules enforce process isolation and
  execution budgets; direct library calls do not have worker isolation.
- Treat source and configuration as untrusted input. Preserve resource limits,
  timeouts, worker recovery, path checks, and terminal escaping. Do not weaken
  safeguards just to make a fixture or benchmark pass.
- Preserve rule IDs, category identifiers, configuration semantics, deterministic
  diagnostics, byte ranges, Unicode coordinates, and the versioned JSON schema.
  Preserve flags, defaults, stdout/stderr routing, and exit codes. Processing
  errors must remain visible even when rules are disabled or output is compact.
  Change public contracts only when explicitly within the agreed scope.

## Rust conventions

- Follow the edition and minimum supported Rust version in `Cargo.toml`.
  Keep `Cargo.lock` consistent and update the pinned Ruff crates together.
- Prefer straightforward control flow, typed state, and exhaustive matches.
  Avoid speculative abstractions, unnecessary allocations, and dependencies.
- Handle failures explicitly. Avoid panics and unchecked assumptions in
  production paths. Justify necessary unsafe code and explain its invariants.
- Fix Clippy findings rather than silencing them; explain necessary exceptions.
- Explain non-obvious decisions in comments and public API contracts in doc
  comments. Follow neighboring code conventions.

## Validation

### When to run checks

- Run tests, builds, linters, or other validation checks only when explicitly
  requested or indispensable to a diagnostic task, such as reproducing a
  reported failure or resolving a reported lint or type error. An implementation
  request alone does not authorize validation. Start with the narrowest check.
- When the user requests full acceptance or PR-ready delivery of code changes,
  run the complete command list under Technical requirements in CONTRIBUTING.md.
  For release readiness, use [Release verification](scripts/verification/README.md)
  and [the artifact workflow](.github/workflows/release-artifacts.yml) as the
  acceptance criteria. Report incomplete or unavailable checks; do not claim
  readiness without evidence.
- When documentation validation is requested, check edited content, links, and
  the diff. Run Rust tests or builds for documentation-only changes only if
  explicitly requested.
- Run full mutation campaigns, external-project stress tests, and release build
  matrices only when explicitly requested.

### Which checks to use

For authorized checks, run from the repository root. Consult CONTRIBUTING.md
for the complete commands and [Tests](tests/README.md) for test selection.
Use `just --list` to discover recipes. Prefer debug builds for development
and test the locally built binary, not a globally installed pysculpt.

Shortcuts do not replace the complete acceptance list in CONTRIBUTING.md.

Use `just test-tooling` for relevant tooling changes and `just test-python` for
local wheel compatibility checks. Use direct Cargo commands from CONTRIBUTING.md
if Just is unavailable.

### Regression tests

Test observable behavior, including the absence of false positives. When
validation is authorized and practical, demonstrate that a regression test
fails before the fix and passes after it. Use temporary directories and
sanitized fixtures. Preserve existing test expectations unless a contract
change is intentional. For requested performance measurements, use comparable
inputs and build configurations.

## Documentation and handoff

Write concise English and update existing documentation when behavior changes.
Report only checks actually performed, including skips and environmental
limitations. When preparing or updating a PR, use the [release template](.github/PULL_REQUEST_TEMPLATE/release.md)
for release preparation PRs and the [default template](.github/pull_request_template.md)
for all other PRs. Use a Conventional Commits title and keep the body under 60 words..

Keep all CI dependencies tracked and available in a clean checkout.

Do not commit, push, create or merge PRs, change release versions or tags, or run
publication workflows without explicit authorization. Route security findings
through [SECURITY.md](.github/SECURITY.md), not public issues.

## Acceptance test organization

Independent Python black-box tests live in [tests/acceptance/](tests/acceptance/README.md).
Keep their scenarios, independent oracles, and platform skips intact. Shared
helpers and all dependencies of CI and distribution verification must be tracked
and available in a clean checkout.
