# Implementation roadmap

## Current phase: CLI user testing

The CLI is in user testing. Until the owner explicitly records that this phase has passed and that no known bugs remain, work is limited to fixing bugs and inaccuracies found during testing. Do not start product improvements or new functionality. After the owner records completion, resume product improvements and feature work.

| Milestone | Status | Acceptance |
|---|---|---|
| M0 Discovery and design | Accepted | Parser selection, scope model, recognition limits, configuration and reporting contracts documented. |
| M1 Core engine | Accepted | Pinned parser builds on Rust 1.98.0. Typed classifiers, recursive scopes, fixture coverage and the shared grouped-order validator are implemented. |
| M2 Structural linter | Accepted | Read-only check implemented. All four MEDIUM findings have passed remediation verification. |
| M2-R1 Correctness and remediation | Original fixes independently verified | All three original findings fixed. Both Rust toolchains and all 12 original release scenarios pass. |
| M2-R2 Class header binding regression | PASS, ready for owner acceptance | M2-04 fixed. Both Rust toolchains pass 58 tests. Release CLI suites pass 13/13 and 21/21. |
| M3 Custom canon and configuration | Accepted | Independent acceptance completed with six quality gates, configuration stress checks and real-world exclusion verification. |
| M4 Release readiness | Implementation complete; independent review pending | JSON v1, rules/explain and four explicit init modes, public docs, native CI and artifact workflows. Local six gates and regressions pass; remote platform jobs remain unexecuted. |

Review each milestone before starting the next. M0 review decisions include the conservative syntax indicators in RULES, the working-directory configuration root, UTF-8 input boundary and the JSON contract. The reference guide leaves these implementation choices open. Existing examples require no changes to the canonical groups.

## Acceptance fixtures

Maintain a fixture case for every Python block in the [examples](references/STYLEGUIDE_EXAMPLES.md), with expected categories as well as complete expected violations. A clean result alone cannot show whether a declaration was recognized.

| Guide sections | Assertions |
|---|---|
| 1–2 | Valid module and class have zero violations. Invalid examples identify OrderService and pay respectively, with correct witnesses. |
| 3–4 | Run each example twice. Splitting factory method ranks introduces a violation in Factory. Moving classmethods after initializers clears the violation in Order. |
| 5–6 | Conditional imports and runtime assignment stay unranked. Async visibility follows the same rules as sync. Protected/private ties are unrestricted. |
| 7–8 | Verify all three Enum examples, lowercase members, alias resolution and the exact offending pair. Assert each decorated method category. |
| 9 | Check valid nested bodies, incorrect placement, inner-only violation and the supplied custom configuration against the placement example. |

M1 includes tests for every category, all five Enum bases and import spellings, ambiguous bindings, ignore lists, descriptor/nonmember exceptions, explicit aliases, annotation-only fields, multiple decorators, overload groups and special names. Exercise empty files, trivia, multiline syntax, future imports, deep nesting within parser limits, nested special classes, opaque conditional/function bodies, unknown statements between known ranks and the 1–4–2–3 witness sequence. Compare built-in groups to the reference TOML and exercise independent in-memory custom orders.

M2 exercises the binary against temporary directory trees, missing and unreadable files, overlapping paths, links, ignores, virtual environments, syntax errors and mixed success. Assert exact decorated and nested locations, Unicode columns, LF/CRLF offsets, exit statuses, deterministic output across argument permutations and byte-for-byte source preservation.

M3 tests cover absent config, both file formats, parent search, same-directory precedence, malformed candidates, invalid types and keys, unknown rules/categories, missing/duplicate categories, empty groups, independent scope overrides, CLI precedence and exclusion roots.

M4 verifies JSON records and empty arrays on clean/error runs, all auxiliary commands, init round-trip and refusal to overwrite. CI prepares stable tests and release builds on Linux, macOS and Windows, plus an explicit Rust 1.98.0 job. Stable quality gates include: cargo fmt --all -- --check, cargo clippy --all-targets --all-features -- -D warnings, cargo test --all-features and cargo build --release. Use direct assertions for structured fields; introduce snapshots only if they simplify reporter tests.

A structural formatter requires a separate design and approval after MVP stabilization. AST spans alone cannot establish comment ownership or safe execution order.

## M4 amended initialization acceptance

The four explicit modes are init, init --pyproject, init --stdout and
init --pyproject --stdout. Acceptance requires identical typed defaults in both
formats; release-CLI diagnostic equivalence with implicit defaults; complete
result validation by the M3 loader; exact preservation of unrelated source bytes,
comments, ordering and supported permissions; safe same-directory atomic
replacement; conflict/symlink refusal; cleanup after write failure; and documented
concurrency limits. Stdout modes must work independently of project state and
write no files. The portable pyproject acceptance suite is included in both CI
and release artifact workflows. Existing M4 regressions and all six quality gates
remain required. Neither this amendment nor acceptance authorizes publication.

## v0.1.0 distribution

Release through PyPI wheels and native GitHub Release archives. Revisit
crates.io, cargo-binstall, Homebrew, Docker/GHCR, shell and PowerShell installers,
Scoop, WinGet, Mise, Aqua, conda-forge, Nix, AUR, pkgx, npm/npx, a dedicated
GitHub Action, pre-commit/prek and other package managers after the first
release, based on user demand.
