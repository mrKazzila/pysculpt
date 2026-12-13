# Install pysculpt

These commands become available once v0.1.0 is published.

## PyPI

Run without installing a persistent command, or choose the installation that
fits your environment:

```sh
uvx pysculpt check .
uv tool install pysculpt
uv add --dev pysculpt
pip install pysculpt
pipx install pysculpt
```

With a uv project dependency, run `uv run pysculpt check .`. After a tool
installation, run `pysculpt check .`. The wheels require Python 3.9 or later
for installation and ship the native executable with no runtime dependencies.
For a pinned invocation, use `uvx pysculpt@0.1.0 check .`.

## GitHub Releases

Choose the archive for your system and download its `.sha256` file from the
[release page](https://github.com/mrKazzila/pysculpt/releases).

| System | Archive target |
| --- | --- |
| macOS ARM64 | `aarch64-apple-darwin` |
| macOS Intel | `x86_64-apple-darwin` |
| Linux x86-64, glibc 2.28+ | `x86_64-unknown-linux-gnu` |
| Linux ARM64, glibc 2.28+ | `aarch64-unknown-linux-gnu` |
| Windows x86-64 | `x86_64-pc-windows-msvc` |

These are the v0.1.0 release targets. See the [readiness report](https://github.com/mrKazzila/pysculpt/blob/main/docs/qa/DISTRIBUTION_READINESS_REPORT.md)
for test status.

From the download directory, run `sha256sum -c ARCHIVE.sha256` on Linux or
`shasum -a 256 -c ARCHIVE.sha256` on macOS, replacing `ARCHIVE` with the full
archive filename. On Windows, compare `Get-FileHash ARCHIVE.zip -Algorithm SHA256`
with the downloaded checksum. For publisher provenance, use
`gh attestation verify ARCHIVE --repo mrKazzila/pysculpt`.

Extract the archive and move `pysculpt` or `pysculpt.exe` to a user-owned
directory on your PATH. Preserve the executable permission on Unix. The native
binary runs without Python. Run `pysculpt --version` and `pysculpt check .` to
verify the installation.
