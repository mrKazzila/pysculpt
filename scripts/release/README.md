# Release helpers

## Purpose

These scripts package local artifacts, assemble a complete bundle, and provide explicit maintainer release commands. Run them from the repository root.

## Contents

| Script | Responsibility |
| --- | --- |
| [package_release.py](package_release.py) | Create a target archive and SHA-256 sidecar from a built binary. |
| [assemble_release.py](assemble_release.py) | Validate a complete bundle and write `SOURCE` and `SHA256SUMS`. |
| [manage.py](manage.py) | Check release metadata, print notes, create/push a tag, or dispatch publication. |

## Usage

Python 3.11+ is required. From the repository root, `python3 scripts/release/package_release.py --target aarch64-apple-darwin --out dist/native` needs a matching built binary and creates archive files. `python3 scripts/release/assemble_release.py bundle <commit-sha> <source-ref>` needs all five target payloads and writes bundle metadata.

`python3 scripts/release/manage.py notes <version>` reads metadata and prints release notes. The optional `just release-tag <version>` creates and pushes a tag after confirmation; `just release-publish <version> <build-run-id>` dispatches the publication workflow. Both use `gh` or Git and can change remote state. `notes` does neither.
