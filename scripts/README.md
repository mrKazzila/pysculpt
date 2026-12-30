# Tooling scripts

GitHub Actions uses these scripts to check changes and verify release artifacts.

| Directory | Responsibility |
| --- | --- |
| [ci/](ci/) | Resolve the MSRV and compare pull requests with their base. |
| [build/](build/README.md) | Build native archives and Python wheels. |
| [release/](release/README.md) | Package artifacts, assemble bundles, and render release notes. |
| [verification/](verification/README.md) | Check release bundles and exercise packaged binaries. |
| [docs/](docs/README.md) | Build and validate the public documentation with isolated dependencies. |

For local development, use [Just](../just/README.md). Run `just build-release`
to build the Rust binary or `just test-tooling` to test the tracked Python helpers.
