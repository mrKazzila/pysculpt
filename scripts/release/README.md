# Release helpers

GitHub Actions runs these Python 3.11+ scripts from the repository root.

| Script | Interface |
| --- | --- |
| [package_release.py](package_release.py) | `--target <Rust-target-triple> --out <directory>` packages a matching built binary. |
| [assemble_release.py](assemble_release.py) | `<bundle> <commit-sha> <source-ref>` validates all five target payloads and writes `SOURCE` and `SHA256SUMS`. |
| [manage.py](manage.py) | `notes <version>` reads [CHANGELOG.md](../../CHANGELOG.md), checks Cargo metadata, and prints release notes. |
| [testpypi.py](testpypi.py) | `python3 -B -m scripts.release.testpypi {approve,check,prepare,validate-artifact-id}` manages the approved wheel manifest, validates the artifact ID, and selects missing staging files. |

## Publication sequence

Manually dispatch `publish-pypi.yml` against the release tag with the exact
successful tagged artifact build run ID. The publisher checks repository workflow
identity, the tag and commit, `SOURCE`, the complete `SHA256SUMS` inventory and
release notes before approving the five wheels. Provenance generation and all
five native-wheel acceptance matrices are part of `release-artifacts.yml`.

```text
Verify artifacts
  → Publish to TestPyPI
  → Verify TestPyPI distribution
  → pypi environment approval
  → Publish to PyPI
  → Verify PyPI distribution
  → Create GitHub draft
```

All staging jobs must succeed before production approval. A failure, cancellation
or skip blocks downstream publication or draft creation. If all five approved
filenames and hashes already match on TestPyPI, the staging upload step skips
and registry verification still runs. For a partial staging upload, the staging
job selects only absent approved files. Reconciliation must emit exactly
`true` for upload or `false` for confirmed reuse. Missing or invalid output
fails the staging job, even when the registry already has all five wheels.
A conflict, duplicate, yank or unexpected file requires maintainer inspection.

Both upload jobs use their existing OIDC Trusted Publisher identities for
`mrKazzila/pysculpt`, workflow `publish-pypi.yml`, with environments `testpypi`
and `pypi`. Both uploads use the exact wheels in the approved bundle, whose
manifest records the version, source, build and publisher runs, and original
SHA256 values. The verify job outputs the immutable artifact ID. Each consumer
requires a single canonical artifact ID from the same publication workflow run.
There is no rebuild between staging and production.

The read-only registry verification jobs check both APIs and the bytes of all
five wheels. They exercise the verified Linux wheel in isolated environments.
See the [registry verification guide](../verification/README.md#approved-registry-verification).

### Deployment environment policy

In GitHub **Settings → Environments**, configure `pypi` with **Required
reviewers** and at least one authorized release reviewer. The production job
references `environment: pypi`. GitHub holds that job until an authorized
reviewer explicitly approves the deployment. Keep `testpypi` automatic, with no
required reviewer or other manual deployment gate. For both environments,
select **Selected branches and tags** and allow intended release tags only.
The repository's tag policy is `v*` with rule type **Tag** and no branch rules.
Confirm the settings independently before dispatching a hardened release.
See [GitHub's environment configuration guide](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments).

### Historical tags and reruns

A workflow dispatched against a historical tag uses the definition at that
tag. Reruns retain the original commit and workflow definition. The `v0.1.0`
and `v0.2.0` workflows do not enforce TestPyPI. The `v0.3.0` workflow retains
optional staging, controlled by `TEST_PYPI_ENABLED`. Removing the variable
causes historical `v0.3.0` dispatches to skip staging. Keep
`TEST_PYPI_ENABLED=true` until the owner explicitly decides to retire
historical publication paths. Mandatory TestPyPI applies to release tags
containing the hardened workflow.

## Publication recovery

- **TestPyPI upload failed.** Inspect the staging upload and exact version in
  the registry. Rerun the affected staging job using the same tag and approved
  build after resolving the failure. Reconciliation accepts existing matching
  files and uploads the missing approved files. An upload race requires
  manual inspection.
- **Published, verification failed.** Confirm the production upload job
  succeeded and select **Re-run failed jobs** in the original run
  (`gh run rerun RUN_ID --failed`) when verification is the only failed gate.
  You can also select the individual **Verify PyPI distribution** job. GitHub
  reuses successful job outputs and reruns the verifier and its dependents.
  The verifier consumes the original production job's approved artifact ID.
  The GitHub draft remains blocked until verification succeeds. Use the same
  run so the tag, commit, inputs and successful publication outcome are retained.
  See [GitHub's rerun semantics](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/re-run-workflows-and-jobs).
- **Production upload failed, timed out or has an uncertain outcome.** Inspect
  the upload step, the version-specific PyPI JSON and Simple APIs, and compare
  the published wheel bytes against the approved manifest. A failed upload can
  leave a partial release, and duplicate versions fail on upload. Keep the
  draft blocked pending a maintainer decision. Avoid **Re-run all jobs** or a
  new publisher dispatch for an already published version. The workflow never
  uses `skip-existing` on PyPI or deletes, yanks, replaces or automatically
  republishes files.
- **Approved artifact expired or release identity cannot be established.** The
  verifier fails closed and the draft stays blocked. Retrieve the original
  tagged build and recorded approval evidence, if still available. Compare the
  exact versions, source identity and all registry wheel hashes independently.
  Have the maintainer decide on manual recovery only after establishing what
  was published. If evidence is insufficient, leave the draft blocked and
  preserve the logs and reports for investigation.

## Owner acceptance

1. Confirm both Trusted Publisher configurations, the tag policies, automatic
   TestPyPI deployment, and required reviewers on `pypi`.
2. On the next explicitly authorized tagged release, confirm the verified build
   identity, the TestPyPI upload or matching-file reuse, and staging registry
   verification. Confirm production waits for explicit environment approval
   after those gates and before any production upload.
3. After approval, confirm the PyPI upload and read-only verification are reported
   separately. Inspect all five SHA256 checks and the seven Linux Python matrix
   rows. Confirm the GitHub draft starts only after successful verification.
4. If verification fails after upload, retry it in the same run and compare
   the approved artifact ID and successful upload job across attempts. Verify
   the draft remains blocked until the retry passes.

The [v0.3.0 publication run](https://github.com/mrKazzila/pysculpt/actions/runs/52474946089)
successfully uploaded to TestPyPI and verified the staging installation before
this hardening. The first release using this workflow confirms the new gates
and reporting on hosted runners.
