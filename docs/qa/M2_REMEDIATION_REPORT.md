# M2-R1 correctness and remediation

**PASS for remediation. Ready for independent re-verification on macOS arm64.** M2 acceptance remains with the project owner. The three original findings have severity MEDIUM. [Original findings](M2_FINDINGS.md) · [Independent acceptance](M2_ACCEPTANCE_REPORT.md) · [Historical measurements](M2_PERFORMANCE_BASELINE.md)

## Reproduction and build identity

The original Rust 1.98.0 release build had SHA-256 `01837f493ffee30485be259a25d82a1fa1cc8feec22056afd5fc579464bf6dcf`, identical to the acceptance artifact. Running `python3 -B demo/m2_edges.py -v` against it reproduced exactly 9 passes and the same three failures. The same unmodified suite passed all 12 scenarios after the corrections. All five added Rust tests also failed against the original production code before passing against the corrected implementation.

Release verification used the repository's `./target/release/pysculpt`, last built by Rust 1.98.0. It reports version 0.1.0 and SHA-256 `c5a89cadff7722046ba784e42442e7cf6538160af399d230c0df7c348f8f1a72`. Its root-directory check analyzed three Python files and returned 0.

## M2-01 · MEDIUM · FIXED

```python
from enum import Enum
f = lambda x=(Enum := object): x
class Regular: pass
class Other(Enum): pass
```

The binding visitor skipped the entire lambda node. Creating this lambda evaluates its parameter default in the enclosing module, invalidating the earlier Enum import. The expected result is an unranked `Other` and exit 0. Before the fix, the CLI ranked it as `enums` and returned 1 with PSC002 at 4:1 against `Regular` on line 3. After the fix the file passes, with one file checked and exit 0.

`src/bindings.rs` now visits the lambda parameters through the existing parameter visitor used for function definitions. Only the defaults of a lambda can contain expressions there. The visitor still skips its body. The resolver invalidates a potentially written binding and preserves other imports.

`Release.test_lambda_default_rebind` covers the original. The new public-API test `parameter_defaults_invalidate_only_enclosing_bindings` checks positional and keyword-only defaults, nested lambdas, regular function defaults, a conditional write, a shadowing parameter, and class-local writes. It checks the category of the affected alias and an independent IntEnum import. With the assignment moved into the deferred lambda body, the release CLI correctly reports a real PSC002 for `Other` at 4:1. The resolver remains syntactic. It does not evaluate conditions, invoke functions, or infer the replacement object's identity.

## M2-02 · MEDIUM · FIXED

```python
import enum
class E(enum.Enum):
    @enum.member
    def f(): pass
    A = 1
```

The method recognizer considered descriptors and visibility but missed explicit Enum conversion. Both declarations are eligible Enum members with equal rank. Before correction, the CLI assigned `public-methods` to `f`, reported PSC001 for `A` at 5:5, and returned 1. After correction both declarations rank as `enum-members` and the CLI returns 0.

`src/recognition.rs` resolves member and nonmember decorators in the recognized Enum's class bindings. Assignments and explicit conversions share the special-name and ignore-list checks. Python applies decorators inside out. An outermost member wrapper forces membership for an eligible name. A nonmember wrapper exposes its value once. A recognized descriptor outside a marker retains its method category. A marker under an indeterminate outer wrapper stays unranked when no outer category is established.

`Release.test_decorated_enum_member` covers the original. Two new public-API tests check all four import spellings, nested Enum scopes, async declarations, nonmember methods and properties, ordinary classes, unrelated decorators, shadowing, exclusions and wrapper order. They verify the actual categories and both declarations in a genuine PSC001. A release fixture with `@e.nonmember` on `run` and a later `@e.member` on `late` reports `late` at 6:5 against `run` on line 4. The scope remains direct function declarations in recognized Enums. Dynamic decorators, arbitrary assignment calls including `wrapped = member(3)`, and indirect inheritance retain the documented limits. Direct nested class declarations retain their guide-defined category.

## M2-03 · MEDIUM · FIXED

```python
b'# heading\rpass\r# coding: latin-1\r'
```

The encoding scanner used Rust's `str::lines`, which kept standalone CR inside a line. As a result, the third-line comment appeared to be part of the first comment. The expected result is one checked UTF-8 file and exit 0. Before correction the CLI rejected latin-1, checked zero files, and returned 2. After correction it checks one file and returns 0. Unsupported declarations on eligible first and second lines still produce an encoding error and exit 2.

`src/parser.rs` now reads the first two physical lines with Ruff's universal-newline iterator. The original bytes, including any BOM and original terminators, still go to the parser. The existing CLI line index and excerpt boundaries already handled CR correctly. A second use of `str::lines` in `src/runner.rs` could include multiple physical lines in the display name for an unnamed multi-line import. That fallback now uses the same iterator. `Cargo.toml` and the root dependency list in `Cargo.lock` make the already locked `ruff_source_file = 0.0.23` a direct dependency. No package version or public API changed.

`Release.test_cr_cookie` covers the original. One new library test exercises 108 inputs covering LF, CRLF, CR, mixed terminators, BOM presence, cookie eligibility, UTF-8 spellings and unsupported declarations. It asserts the byte range of `class Café` in the original text. All 108 cases were also run through the release CLI with expected exits and source snapshots. A second new test checks an unnamed multiline import following `É = '雪'` at 4:10, its single-line excerpt, original bytes, and a CR-delimited syntax error at 2:4. The encoding policy remains restricted to UTF-8, and columns count Unicode scalar values.

## Regression results

| Rust suite | Existing | Added | Passed per toolchain |
|---|---:|---:|---:|
| CLI | 10 | 1 | 11 |
| Engine and public API | 19 | 4 | 23 |
| Style guide and canonical groups | 18 | 0 | 18 |
| Independent typed category identities | 2 | 0 | 2 |
| **Total** | **49** | **5** | **54** |

The independent typed tests exercised all 14 × 14 directed class-category pairs under the built-in and strict orders and separately checked module ties. The adversarial CLI suite retained its 24 Enum pair fixtures. Both execution/import markers remained absent. Permission failures, link cycles, hard links, ignore rules, PTY color, mixed errors, long lines, 3,001 expected violations and a class nesting depth of 80 all passed.

| Acceptance seed | Random permutations per scope | Module / class files | Expected PSC002 / PSC001 | Scenarios |
|---:|---:|---:|---:|---:|
| 20261210 | 64 | 176 / 222 | 561 / 696 | 21/21 |
| 41 | 1,000 | 1,112 / 1,158 | 7,875 / 9,208 | 21/21 |
| 42 | 1,000 | 1,112 / 1,158 | 7,855 / 9,263 | 21/21 |

The three configurations generated 4,938 ordering fixtures in total, counting the fixed pairs repeated between seeds. Each configuration passed again through the original QA observer, which snapshots entry names, file contents, modes and link targets around each invocation of the same release binary. The generator's repeated-output comparisons passed. These repeat runs add no unique fixtures.

In the timed disappearance probe, the parent removed temporary `z.py` during processing of a 700,000-byte `a.py` with 50,000 definitions. At 9 ms all three trials returned 2, checked one file and reported one read error. At 25 ms the binary checked both files and returned 0. This observation depends on scheduling.

## Real-world regression

Fresh local `git archive` exports used the revisions below. The historical binary and the corrected binary ran in each export with color disabled. Their stdout matched byte for byte, including diagnostic identities, locations, witnesses, excerpts, order and summary. Each run returned 1 with empty stderr. Whole-tree snapshots before and after each binary invocation matched.

| Project | Revision | Checked before / after | PSC001 before / after | PSC002 before / after | Errors |
|---|---|---:|---:|---:|---:|
| payment-processing | `a76e9d937c9ee62904fb4886ea6f026adee8a5ee` | 141 / 141 | 1 / 1 | 3 / 3 | 0 |
| shortener_url_api | `c002129454affbd85e2fa0b77073f0572c7686ed` | 145 / 145 | 3 / 3 | 14 / 14 | 0 |
| layer_arch (layer-arch) | `60dc07ca46c8b95dfbbdc4d98f62fd1c22d04bf4` | 27 / 27 | 8 / 8 | 0 / 0 | 0 |
| FastStream | `7489680b7c048fb80cd393bc3cdee6add677f0f9` | 2,049 / 2,049 | 353 / 353 | 98 / 98 | 0 |

All 2,362 exported Python files were analyzed. None of the 480 external diagnostics changed. Manual source inspection covered five examples. In payment-processing, public `run_app` follows `_run_app`. In shortener_url_api, `update` follows classmethod `create`. In layer_arch, `create_payment` follows staticmethod `_validate_amount`. In FastStream, `remove_api_dir` and `render_navigation` both follow `_get_submodules`. The corrected synthetic examples above exercise the changed outputs directly. The remaining external diagnostics were compared mechanically.

## Release performance

The original `demo/m2_measure.py` ran on MacBookPro18,3, Apple M1 Pro, 8 cores, 16 GB, macOS 27.2.1 arm64, with the Rust 1.98.0 release profile. Each workload used six processes. The table gives the median of the final five and the maximum child RSS over all six. Timings include reporting to temporary files. Snapshot reads outside the timer warm the filesystem cache.

| Workload | Files / diagnostics | First run, ms | M2 median → R1, ms | Change | M2 peak → R1, MiB |
|---|---:|---:|---:|---:|---:|
| FastStream, 3,996,859 Python bytes | 2,049 / 451 | 107.14 | 112.25 → 108.12 | −3.7% | 7.06 → 7.20 |
| Small files, 42,000 Python bytes | 3,000 / 0 | 70.37 | 69.52 → 69.09 | −0.6% | 3.97 → 3.94 |

A same-session control with the original binary measured 109.52 ms / 7.16 MiB and 67.95 ms / 3.97 MiB respectively. The corrected FastStream peak was 0.14 MiB above the published baseline and 0.04 MiB above this control. The required workloads show comparable time and memory. The benchmark also completed the one-function, 300-file and 5,001-function workloads, including all 5,000 expected diagnostics from the large module. Measurements cover warm-cache runs.

## Quality gates and recommendation

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | 0 |
| `cargo clippy --locked --all-targets --all-features -- -D warnings` | 0, clean |
| `cargo test --locked --all-features` | 0, 54 passed on stable 1.100.1 |
| `cargo build --locked --release` | 0 |
| `cargo +1.98.0 test --locked --all-features` | 0, 54 passed |
| `cargo +1.98.0 build --locked --release` | 0, verified local release artifact |

macOS arm64 was runtime-tested. Linux and Windows remain **NOT TESTED**. Independent re-verification is recommended for the three fixes. Owner approval of M2 remains pending.
