# M4 amendment — pyproject.toml initialization

## Status

**REVIEW: implementation and local verification complete; ready for independent review.**
This report supersedes the initialization restrictions and test totals in the
original M4 report, which remains historical evidence. No commit, push, tag,
release or registry publication was performed. Version remains 0.1.0.

## Implemented contract

| Command | Behavior |
|---|---|
| init | Exclusively create a standalone pysculpt.toml. |
| init --pyproject | Append to the existing current-directory pyproject.toml. |
| init --stdout | Print standalone defaults without filesystem changes. |
| init --pyproject --stdout | Print namespaced defaults without filesystem changes. |

Both formats derive all 25 categories and built-in equal-priority groups from the
same typed defaults; rule identifiers come from the same static metadata. No
classification, canonical order, JSON contract or text reporter changes were made.

The updater preserves the original bytes as an exact prefix, including comments,
formatting, table order and unrelated project/Ruff/tool settings. It adds a
separator when the original has no trailing newline. The new block uses CRLF for
consistently CRLF input, otherwise LF; original mixed endings are untouched.

It rejects missing/non-regular/symlink targets, invalid TOML, existing pysculpt
namespaces (including empty, nested, inline and scalar forms), incompatible tool
structures and any local standalone entry. Closed inline tool tables cannot be
extended by appended table headers and are refused. No ancestor search, automatic
format choice, force overwrite, merging, migration or interactive mode is added.
Both stdout modes work in every tested configuration state and emit only TOML.

## Safe replacement

The complete candidate is parsed and validated through the M3 loader before
writing. A nonblocking file lock and retained file identity handle protect against
cooperating writers. Identity, content, length, modification time and supported
permissions are rechecked before a same-directory atomic replacement. The original
file is never truncated. The temporary file is fully written and synced first;
ordinary failure paths remove it.

Unix mode bits and matching owner/group are preserved. Extended ACLs or incompatible
replacement ownership are refused with an actionable --stdout alternative. This
avoids silently discarding permissions. Windows uses ReplaceFileW with flags=0,
without suppressing ACL errors; native DACL verification is prepared but not run
here. Read-only targets are refused.

Remaining limitations are explicit in CONFIGURATION.md: noncooperating editors
can race in the final check-to-replacement interval; file locks do not provide a
portable compare-and-swap rename. A standalone file can also appear after its
final check. Atomic visibility is not crash/power-loss durability. Abrupt
termination or OS failures can leave a temporary file. Inode/hard-link identity,
arbitrary Unix xattrs and old modification times are not preserved.

The new permission check initially treated Darwin's ENOENT result for a live file
without an ACL as failure. It was corrected before final verification. The local
suite verifies both ordinary no-ACL files and refusal without loss of an explicit
macOS ACL. No core analyzer correction was necessary.

## Dependencies and architecture

The CLI configuration loader now exposes validation of in-memory pyproject text
through its existing parser/schema path. The core library remains unchanged.
Previously locked packages are reused: tempfile is promoted from dev-only to
runtime; same-file becomes cross-platform; windows-sys 0.61 provides ReplaceFileW;
libc provides Linux ACL detection. No package versions or Ruff pins changed and
no toml_edit dependency was introduced. Both stable and Rust 1.98.0 builds pass.

API references: [Rust file locking](https://doc.rust-lang.org/std/fs/struct.File.html),
[Windows replacement and DACL behavior](https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-replacefilew).

## Verification

All runs used rebuilt project binaries, not an installed pysculpt.

| Check | Actual result |
|---|---|
| Rust stable 1.100.1 | 74 passed: previous 72 plus 2 safety unit tests |
| Rust MSRV 1.98.0 | 74 passed |
| Existing M2 adversarial | 13/13 |
| Existing M2 black-box | 21/21, no skips |
| Existing M3 configuration | 11/11 |
| M3 independent | 200 orders, 400 rule combinations, 22 invalid, 17 discovery |
| M3 completion | 113/113, including 50 nested orders |
| Existing M4 release suite | 15/15 |
| New pyproject release suite | 14 passed; 2 explicit OS-specific skips |
| Amendment smoke | 11/11 expected exits |
| Extracted macOS ARM64 archive | Both M4 suites pass; same 2 platform skips |
| Both workflows, actionlint | PASS |

The new Python suite independently parses TOML/JSON and checks original-byte
prefixes and complete document validity, 16 content/line-ending combinations,
14 namespace/invalid-document cases, Unicode paths/content, comments, existing
tools, no trailing newline, repeat attempts, stdout independence, both generated
formats versus implicit defaults in text and JSON, permissions, symlink refusal,
missing/ancestor files, standalone conflicts, two concurrent initializers, locks,
unwritable directories and injected write failure with temporary-file cleanup.
Rust safety tests separately exercise in-place content changes, replacement file
identity changes and cleanup after a failed rename/replacement.

POSIX write failure was injected with RLIMIT_FSIZE and SIGXFSZ ignored only in the
child process. The CLI returned 2 with File too large, and the original file and
directory snapshot were unchanged. The two local skips are the Linux extended-ACL
and Windows DACL cases; macOS extended-ACL refusal ran successfully. CI runs the
new suite on all supported runners, with explicit skips for unsupported operations.
Linux ACL tests additionally report a skip if setfacl/getfacl are unavailable.

The exact amendment smoke stdout/stderr and exit statuses are recorded in
M4_PYPROJECT_SMOKE_OUTPUT.txt ([archive recovery](README.md#local-archive)). Example:

```text
$ pysculpt init --pyproject
Added pysculpt configuration to pyproject.toml
# exit 0; a repeated attempt returns 2
```

### Required quality gates

Every command completed with exit 0:

| Command | Result |
|---|---|
| cargo fmt --all -- --check | PASS |
| cargo clippy --locked --all-targets --all-features -- -D warnings | PASS |
| cargo test --locked --all-features | PASS, 74 tests |
| cargo build --locked --release | PASS |
| cargo +1.98.0 test --locked --all-features | PASS, 74 tests |
| cargo +1.98.0 build --locked --release | PASS |

Also passed: locked/offline Cargo metadata inspection and the native
`cargo build --locked --release --target aarch64-apple-darwin`.
Raw local logs are in the historical evidence directory.
Cargo package/publish was not run.

### Real-world regression

FastStream `<historical FastStream checkout>`, revision
`7489680b7c048fb80cd393bc3cdee6add677f0f9`, full source scope:
2049 checked files, 451 violations (PSC001 353, PSC002 98), no errors.
Text stdout SHA-256 remains
`f8e560ad205d9d1a373d00c2bcf73562357c1e42f16e277c9b21e06bf7edf2dc`.
Text/JSON identities, generated standalone defaults and rule filtering remain
equivalent. External source snapshots are unchanged. Namespaced/default
configuration equivalence was checked independently on isolated CLI fixtures.

## Platform and release status

| Platform | Runtime |
|---|---|
| macOS ARM64 | PASS locally |
| macOS Intel | NOT TESTED |
| Linux x86-64/ARM64 | NOT TESTED |
| Windows x86-64 | NOT TESTED |

No remote workflow ran; source changes were not pushed. Workflow preparation and
actionlint do not constitute native runtime verification. In particular Windows
replacement/DACL behavior and Linux ACL refusal still require their native jobs.

The native macOS archive was rebuilt and both release suites were run against its
extracted executable. Its contents are still only executable, LICENSE and
INSTALLATION.md. The previous archive was preserved under the local evidence
directory rather than overwritten.

Archive: `dist/pysculpt-0.1.0-aarch64-apple-darwin.tar.gz` (1935327 bytes).
SHA-256: `3eb4bb6f80703265eb5a78d13a1ad5d3f4088a60ccce61858faac874230a6596`.

## Changed files

Relative to the pre-amendment working tree, whose M4 changes were already uncommitted.

- `src/config.rs`
- `src/main.rs`
- `src/init.rs`
- `src/cli.rs`
- `docs/ARCHITECTURE.md`
- `docs/RELEASING.md`
- `docs/ROADMAP.md`
- `docs/CONFIGURATION.md`
- `.github/workflows/release-artifacts.yml`
- `.github/workflows/ci.yml`
- `README.md`
- `Cargo.toml`
- `Cargo.lock`
- `CHANGELOG.md`
- `CONTRIBUTING.md`
- `src/init/permissions.rs`
- `demo/m4_pyproject.py`
- `docs/qa/M4_PYPROJECT_SMOKE_OUTPUT.txt`
- `docs/qa/M4_PYPROJECT_REPORT.md`

Existing M1–M4 tests and historical reports/scripts remain intact. Public docs,
CLI messages, new tests and this amendment report are in English. README, CLI help,
configuration/architecture docs and M4 acceptance criteria describe all four modes.

## Recommendation

Submit the amendment for independent M4 review. No confirmed local implementation
blocker remains. Require native platform results before claiming release support,
and explicit owner approval before commit/push or publication. Distribution work
has not begun.
