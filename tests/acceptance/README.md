# Acceptance tests

Independent Python checks exercise the Rust release executable through subprocesses.
They use only the standard library and preserve their own expected results and
ordering oracles; analyzed fixtures are never imported or executed.

| Script | Responsibility |
| --- | --- |
| `cli_contract.py` | Portable CLI, JSON contract, diagnostics, initialization and source preservation. |
| `pyproject_init.py` | Pyproject initialization, permissions, concurrent writes and platform-specific safeguards. |
| `release_edges.py` | POSIX terminal, filesystem, encoding and classification regressions. |
| `declaration_order.py` | Generated declaration orders, classification and filesystem discovery. |
| `configuration.py` | Configuration precedence, custom order, filters and errors. |
| `configuration_matrix.py` | Seeded independent ordering oracle, rule-selection matrix and invalid configuration. |
| `discovery_and_ordering.py` | Schema validation, paths, exclusions, deterministic discovery and nested ordering. |
| `helpers.py` | Shared source-tree snapshots; no binary invocation on import. |

From the repository root, build with `cargo build --locked --release`, then run
`just test-acceptance` and, on POSIX, `just test-acceptance-posix`.
Without Just, run `python3 -B tests/acceptance/<script>.py target/release/pysculpt`;
`release_edges.py` takes unittest options instead and resolves that binary from
its own location. The portable suites also accept unittest selectors or `-v`.
Use Python 3.11+ and append `.exe` to the binary path on Windows.

CI runs the two portable suites on every native platform and the other five on
POSIX. Preserve explicit permission, symlink and OS-specific skips.
[Distribution verification](../../scripts/verification/README.md) runs portable
contracts against packaged binaries and the discovery suite on POSIX. All suite
scripts and shared helpers are tracked and available in a clean checkout.
