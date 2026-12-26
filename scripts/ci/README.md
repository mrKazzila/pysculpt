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

## Publisher schema rollout

The trusted default-branch publisher accepts completed schema v1 reports and
schema v2 completed or intentionally skipped reports. Each version is validated
separately; unknown versions, statuses, outcomes, fields and invalid counters
are rejected before publication. v2 supports failed-file BASE/HEAD counters,
processing-error summaries and bounded escaped examples. v1 retains its checked
file delta column. Artifact digests, workflow/run/attempt/PR identities, stale
comment protection and pre-write rechecks remain required.

Land the publisher compatibility PR first, independently of the benchmark
optimization. After its merge to main, synchronize ci/benchmark-optimization
with that main commit, resolve publisher validation differences in favor of the
strict version-specific validation, and rerun the producer/publisher fixtures
and tooling checks before the optimization PR proceeds. Before that merge, do
not synchronize or enable the v2 producer: workflow_run uses trusted main code.
Use a Draft PR for the compatibility change until review and required CI finish.
No schema negotiation flag or publication-error suppression is needed.

## Release runner recovery

`Release / Retry infrastructure failures` observes completed `Release / Build
artifacts` runs. Its definition must exist on the default branch before GitHub
can start it. Only trusted default-branch controller code runs with
`actions: write`; it neither checks out the originating commit nor downloads
its artifacts. It never invokes a publication workflow.

All five native build targets are eligible. Recovery requires the exact GitHub
Actions failure annotation `The job was not acquired by Runner of type hosted
even after multiple attempts`, no other failure annotation, no assigned runner,
and no executed steps. Repository, workflow, check suite, job, source ref, commit,
event and attempt identities must match. Only tagged pushes and manual artifact
builds qualify. Deleted or moved refs fail closed. Successes, build/test/audit/
acceptance/checksum/provenance failures, unknown messages, and workflow-wide
cancellations require no automatic action. Missing logs alone prove nothing.

The controller waits 45 seconds, rechecks current state and evidence, and uses
the REST job rerun endpoint. GitHub reruns that job and its dependents with the
original commit, ref and inputs; unrelated successes are retained. Confirmed
failures are selected in ascending job-ID order, one per rerun. The entire run
has three total attempts, including the initial attempt, so multiple affected
targets share two recovery opportunities. Unrelated failures remain visible.

Controllers are serialized per original run. Stale events and active runs cannot
request a retry. An uncertain POST is never repeated; manually rerunning the
controller also refuses to issue requests. The summary records classifications,
evidence, decisions, remaining attempts, API responses and observed release
status. A retry request is not a successful release.

Do not rely on a `GITHUB_TOKEN` rerun producing another `workflow_run` controller.
The same controller polls both recovery attempts for up to three hours. This is
an observation limit, not a queue deadline: it never cancels the artifact run or
changes GitHub's native allocation/abandonment handling. If observation ends,
the controller is unavailable, the annotation changes, or the budget is spent,
manual inspection is required. GitHub runner capacity is not guaranteed.
See GitHub's [rerun semantics](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/re-run-workflows-and-jobs)
and [token event restrictions](https://docs.github.com/en/actions/concepts/security/github_token).

For manual recovery, first inspect the original run and controller summary and
wait for any active run/controller to finish. Check the original job annotations
and actual build failures. Select the affected job's rerun control, or use
`gh api --method POST repos/mrKazzila/pysculpt/actions/jobs/JOB_ID/rerun` after
confirming its current identity. Use a broader failed-job rerun only after
reviewing all failures. Retry the original artifact run, not the controller or
publication workflows. Publication still needs its separate owner decision.
