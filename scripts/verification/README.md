# Release verification

## Purpose

These scripts inspect release artifacts and exercise the installed CLI. Run them from the repository root.

## Contents

| Script | Responsibility |
| --- | --- |
| [verify_distribution.py](verify_distribution.py) | Check bundle integrity, native archive, wheel, and CLI behavior. |
| [verify_release_build.sh](verify_release_build.sh) | Check a GitHub build run and download its distribution. |
| [verify_worker_deadline.py](verify_worker_deadline.py) | Exercise worker deadline and recovery with a disposable process. |

## Usage

With Python 3.11+ and local artifacts for the current macOS, Linux, or Windows target, run `python3 -B -m scripts.verification.verify_distribution --dist bundle` from the repository root. The optional `just release-verify` uses the same default bundle. Verification reads the artifacts but creates temporary install environments and runs the CLI.

Run `python3 -B scripts/verification/verify_worker_deadline.py <binary-path>` on macOS or Linux with a compatible built binary; it stops and kills a disposable worker. `verify_release_build.sh` is for GitHub Actions: it requires `RUN_ID`, `GITHUB_REPOSITORY`, `GITHUB_SHA`, `GITHUB_REF`, and `GITHUB_REF_NAME`, plus `gh` and `jq`. It downloads into `bundle/` and writes `release-notes.md`; it does not publish.
