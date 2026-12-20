# Release helpers

GitHub Actions runs these Python 3.11+ scripts from the repository root.

| Script | Interface |
| --- | --- |
| [package_release.py](package_release.py) | `--target <Rust-target-triple> --out <directory>` packages a matching built binary. |
| [assemble_release.py](assemble_release.py) | `<bundle> <commit-sha> <source-ref>` validates all five target payloads and writes `SOURCE` and `SHA256SUMS`. |
| [manage.py](manage.py) | `notes <version>` reads [CHANGELOG.md](../../CHANGELOG.md), checks Cargo metadata, and prints release notes. |
