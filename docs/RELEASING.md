# Release procedure

Cargo.toml supplies the release version. A single source revision produces
five Maturin wheels and five matching native archives. Each archive has a
SHA-256 companion file.

## Rehearsal

Dispatch `release-artifacts.yml` on the reviewed release branch. It runs the
existing cross-platform quality gates, builds the native matrix, and exercises
the installed wheels and extracted archives. Linux builds use pinned manylinux
images. The final job checks the expected bundle contents and records the source
SHA, ref and checksums. A branch run builds artifacts without publishing.

## After owner approval

1. Confirm PyPI name availability and set up the pending Trusted Publisher for
   `mrKazzila/pysculpt`, workflow `publish-pypi.yml`, environment `pypi`.
   Protect that environment with the approved tag and required reviewers.
   Confirm that the repository supports artifact attestations and protect the
   release tag from modification.
2. Require a passing rehearsal for the release revision. Verify its
   platform results and release notes. Create the tag with
   `git tag -a v0.1.0 APPROVED_SHA -m "pysculpt v0.1.0"` and push it with
   `git push origin refs/tags/v0.1.0`.
3. Run `gh workflow run release-artifacts.yml --ref v0.1.0` and wait for every
   job to pass. Download the `distribution` artifact with
   `gh run download RUN_ID -n distribution -D bundle`. Compare `bundle/SOURCE`
   with the approved SHA and tag ref. From inside the bundle, run
   `sha256sum --strict -c SHA256SUMS`. Verify the archive attestations with
   `gh attestation verify ARCHIVE --repo mrKazzila/pysculpt --signer-workflow
   mrKazzila/pysculpt/.github/workflows/release-artifacts.yml`.
4. Create the draft with `gh release create v0.1.0 bundle/native/* --verify-tag
   --draft --title v0.1.0 --notes-file RELEASE_NOTES`. After reviewing the assets
   and notes, publish with `gh release edit v0.1.0 --draft=false`. Download an
   archive and checksum from the public release, verify it and run a real
   `pysculpt check`.
5. Run `gh workflow run publish-pypi.yml --ref v0.1.0 -f build_run=RUN_ID`.
   The workflow checks the tagged build's identity, wheel count and checksums.
   Review that successful verification before approving the protected `pypi`
   environment. After publication, run `uvx pysculpt@0.1.0 check .` on a Python
   fixture and verify the published wheel set.

If a step fails, stop and review the published state before approving a retry.
