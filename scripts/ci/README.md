# CI checks

The mandatory `CI / Checks` gate covers Linux and Windows tests, formatting,
Clippy, MSRV, tooling, workflow security, and dependencies. `CI / macOS` is a
separate non-blocking PR workflow. Both use `test_platform.sh` for locked Rust
tests, a release binary build, portable CLI acceptance tests, and POSIX tests
on Unix. Both reusable workflows must succeed before release artifacts build.
macOS runner unavailability can delay releases while regular PR work proceeds.
macOS-specific regressions may reach `main`, but cannot pass release gates.
See [contributor guidance](../../CONTRIBUTING.md#github-actions) for reruns and
recommended Rulesets. Comparison remains observation-only.

## Pull request comparison

The comparison builds the PR's exact base and head SHAs with locked Cargo
resolution and separate build directories. Both binaries check the same
snapshot of each public project using the built-in rules and an explicit empty
configuration. Add a project by adding its GitHub repository and full commit
SHA to [corpus.json](corpus.json).

On Ubuntu the comparison alternates which revision runs first. It takes three
measurements per revision and cache state, then reports medians. A cold sample
starts with a fresh pysculpt cache directory. The warm sample immediately
reuses that directory. The host page cache is shared. Wall-clock time includes
the CLI and parser worker and excludes checkout and compilation. GNU time
reports the largest resident-set high-water mark, in KiB, across the process
and its waited-for children. It does not sum simultaneously resident memory.
When the runner permits hardware counters, a separate warm invocation of
`perf stat` counts instructions with child-process inheritance. Missing
measurements are shown as `Unavailable` in Markdown summaries and PR comments,
and remain `null` in machine-readable JSON. Missing values are never zero.
Shared-runner load, system page caches,
and pysculpt's bounded cache can affect comparisons and warm hit rates.

The JSON artifact includes the raw observations, diagnostic differences,
processing errors, file counters, and summaries. The Markdown and job summary
show percentage deltas from BASE. Rule IDs are reported as changed when a
violation at the same path, scope, and declaration spans changes rule. Report
schema errors, unexpected exits, crashes, and timeouts are recorded separately.
Timing deltas require the same file counts and processing errors on both sides.
Completed checks with matching errors retain their measurements and display the
processing-error status. There are no blocking regression thresholds.

To run locally on Linux with Git, GNU time, and Python 3.11+, build both
revisions with `cargo build --locked --release` in separate checkouts or target
directories. Run `python3 -B scripts/ci/compare.py --help` for the binary, SHA,
and output arguments. Run `just test-tooling` for offline regression scenarios.

The publisher uses default-branch code. It checks the workflow, run attempt,
artifact digest, and current open PR identities before creating or updating
its bot comment. Artifacts remain data throughout publication. The comment
uses bounded numeric fields and validated project labels from the PR's
report. The linked run retains the detailed artifacts for 14 days.
