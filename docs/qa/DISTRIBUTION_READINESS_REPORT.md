# v0.1.0 distribution readiness

**Publication is pending.** The release candidate needs a passing native GitHub
Actions matrix and explicit owner approval.

## Release contents

| Channel | Ship | Verification |
| --- | --- | --- |
| PyPI | Five platform-specific Maturin wheels | ARM64 macOS wheel verified locally through pip, pipx, uvx, uv tool and a locked uv project dependency. The Linux ARM64 wheel passed installation with pip in the pinned manylinux environment. Publish from the approved tagged build with OIDC. |
| GitHub Releases | Five native archives and their SHA-256 files | ARM64 macOS and Linux archives verified locally. Other targets require the matrix below. |

The prepare workflow runs the existing six quality gates, creates both artifact
types on each native target, tests their installed executables and assembles the
checksummed bundle. It attests tagged builds. The separate PyPI workflow verifies
the tagged run and only publishes from the protected `pypi` environment.
Pinned manylinux build images are part of the Linux build process.

## Verification

| Target | Current result |
| --- | --- |
| macOS ARM64 | PASS. Wheel installed via pip and archive extracted with executable permissions. SHA-256 and executable bytes matched. Version/help, clean checks, structural violations, processing errors, JSON, Unicode and spaced paths, init, completion installation, worker deadline and recovery passed. The two Linux/Windows-specific cases in the pyproject suite were skipped. |
| macOS Intel | FAIL under Rosetta. The wheel installs and the archive extracts. Both binaries report the release version, then fail a real check with no parser response. Native Intel CI remains NOT TESTED. |
| Linux GNU ARM64 | PASS in the pinned ARM64 manylinux_2_28 environment. All 83 Rust tests passed. The installed wheel and extracted archive passed real checks, worker memory ceiling, deadline and recovery. The Python regression suites skipped four cases that require other platforms or different filesystem privileges. The hosted runner remains NOT TESTED. |
| Linux GNU x86-64 | NOT TESTED. |
| Windows x86-64 | NOT TESTED. |

All six Rust gates passed locally. The stable and Rust 1.98.0 test runs each
passed 83 tests. `actionlint` and `git diff --check` passed. A local fixture
tested bundle assembly, including rejection of an unexpected sdist and a
mismatched release tag. Only the Linux x86-64 and Windows files in that assembly test were
placeholders. No hosted release workflow was dispatched.

Local artifacts and logs are under `dist/local/m5-slim/`. The Intel files
are development artifacts pending native verification. The worker and Rust
source code were preserved.

See the [release procedure](../RELEASING.md) for owner setup and approval
steps.
