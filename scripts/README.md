# Tooling scripts

## Purpose

These scripts build, assemble, and verify release artifacts. Run commands from the repository root; prefer `just` recipes when they cover the task.

## Contents

| Directory | Responsibility |
| --- | --- |
| [build/](build/README.md) | Build native archives and Python wheels. |
| [release/](release/README.md) | Package artifacts and manage release commands. |
| [verification/](verification/README.md) | Check distributions, release runs, and worker deadlines. |

## Usage

From the repository root, use `just --list` to discover recipes. For example, `just build-release` builds the Rust binary, and `just test-tooling` runs the tooling tests. Release recipes are available only when the optional, ignored `just/local.just` exists.
