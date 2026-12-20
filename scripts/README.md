# Tooling scripts

GitHub Actions uses these scripts to build, assemble, and verify release artifacts.

| Directory | Responsibility |
| --- | --- |
| [build/](build/README.md) | Build native archives and Python wheels. |
| [release/](release/README.md) | Package artifacts, assemble bundles, and render release notes. |
| [verification/](verification/README.md) | Check release bundles and exercise packaged binaries. |

For local development, use [Just](../just/README.md). Run `just build-release`
to build the Rust binary or `just test-tooling` to test the tracked Python helpers.
