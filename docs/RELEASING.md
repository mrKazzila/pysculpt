# Release preparation

The proposed first public version is 0.1.0; it is currently unreleased. Cargo
metadata names pysculpt, the actual GitHub repository, MIT license, README and
Rust 1.98 MSRV. Ruff dependencies remain pinned at 0.0.23.

CI prepares stable Linux, macOS and Windows test/release builds, Linux fmt/clippy,
and an explicit Rust 1.98.0 job. The portable M4 Python suites, including pyproject initialization, run on all three
platforms. Historical M2/M3 scripts run on Unix because of PTY and POSIX filesystem
assumptions. Existing Rust coverage is retained; path expectations use native
separators. Portable tests cover hard-link deduplication on Windows too.
Symlink tests explicitly skip only on missing Windows symlink privilege;
permission-mode tests skip on Windows or when permissions cannot be enforced.
Native Windows console/ACL behavior beyond these checks remains a gap.

## Artifact workflow

`release-artifacts.yml` is workflow_dispatch only, with contents: read and no
publishing credentials. It neither creates tags nor publishes releases/packages.
It tests and builds natively with locked resolution, runs the release CLI contract,
and uploads CI artifacts.

| Runner | Target |
|---|---|
| macos-15 | aarch64-apple-darwin |
| macos-15-intel | x86_64-apple-darwin |
| ubuntu-24.04 | x86_64-unknown-linux-gnu |
| ubuntu-24.04-arm | aarch64-unknown-linux-gnu |
| windows-2025 | x86_64-pc-windows-msvc |

Labels follow the [GitHub runner inventory](https://docs.github.com/en/actions/reference/runners/github-hosted-runners).
All five requested architectures have preparation jobs; no cross-compiler is
required. No target is certified until its native job passes. Older operating
systems and musl are not certified; review compatibility before publication.

Python 3.11+ `scripts/package_release.py --target TARGET` reads Cargo.toml,
checks the executable version and exclusively creates
`dist/pysculpt-VERSION-TARGET.tar.gz` (Unix) or `.zip` (Windows) plus a SHA-256
companion file. Archives contain only the executable, LICENSE and standalone
INSTALLATION.md under a predictably named directory. Existing archives are not
overwritten. Hashes verify integrity, not publisher authentication.

## Approval boundary

M4 prepares implementation for independent final MVP acceptance. Local results
and unexecuted platform jobs are reported separately in docs/qa/M4_REPORT.md.
There is no remote result until the owner authorizes pushing and jobs execute.
Final acceptance and publication require owner approval. Do not tag, push,
publish releases or upload to registries as part of artifact preparation.
Homebrew, crates.io, PyPI, npm and pre-commit integration belong to a separate
post-MVP distribution milestone.
