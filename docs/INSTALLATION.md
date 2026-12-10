# Installation

pysculpt is a standalone Python structural linter. The executable does not require
Python. Source builds require Rust 1.98.0 or later:

```sh
cargo build --locked --release
cargo install --path . --locked
```

## Release binaries, once available

Visit https://github.com/mrKazzila/pysculpt/releases and choose the matching target.
Release preparation does not imply that a release has been published.

| Platform | Target |
|---|---|
| macOS ARM64 | aarch64-apple-darwin |
| macOS Intel | x86_64-apple-darwin |
| Linux x86-64, GNU libc | x86_64-unknown-linux-gnu |
| Linux ARM64, GNU libc | aarch64-unknown-linux-gnu |
| Windows x86-64 | x86_64-pc-windows-msvc |

Archives are named `pysculpt-VERSION-TARGET.tar.gz` on Unix and
`pysculpt-VERSION-TARGET.zip` on Windows. Each has a companion `.sha256` file.
Verify before extracting: `sha256sum -c ARCHIVE.sha256` on Linux, or
`shasum -a 256 -c ARCHIVE.sha256` on macOS. On Windows compare
`Get-FileHash ARCHIVE.zip -Algorithm SHA256` with the companion file.

Extract the archive and place `pysculpt` (or `pysculpt.exe`) in a directory on
PATH. Preserve Unix executable permissions. Run `pysculpt --version`, then
`pysculpt check .`. Keep the included MIT license.

Only macOS ARM64 has local M4 runtime evidence. Other target jobs are prepared,
not yet remotely executed. Native CI builds establish compatibility with their
runner images only; older macOS, older GNU libc distributions, musl Linux and
Windows ARM64 are not certified. macOS signing/notarization and OS package
managers are outside this release preparation.

Configuration and JSON documentation are available in the repository:
https://github.com/mrKazzila/pysculpt/tree/main/docs
