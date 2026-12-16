#!/usr/bin/env bash
set -euo pipefail
[[ "$RUN_ID" =~ ^[1-9][0-9]*$ ]]
[[ "$GITHUB_REF" == refs/tags/v* ]]
workflow=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/release-artifacts.yml" --jq .id)
data=$(gh api "repos/$GITHUB_REPOSITORY/actions/runs/$RUN_ID")
jq -e --arg sha "$GITHUB_SHA" --arg tag "$GITHUB_REF_NAME" --argjson workflow "$workflow" '
  .workflow_id == $workflow and .head_sha == $sha and .head_branch == $tag and
  (.event == "push" or .event == "workflow_dispatch") and
  .status == "completed" and .conclusion == "success"
' <<< "$data"
gh run download "$RUN_ID" --repo "$GITHUB_REPOSITORY" --name distribution --dir bundle
python3 - <<'CHECK'
import os
from pathlib import Path
from scripts.verification.verify_distribution import verify_bundle
verify_bundle(Path("bundle"))
assert Path("bundle/SOURCE").read_text().splitlines() == [os.environ["GITHUB_SHA"], os.environ["GITHUB_REF"]]
CHECK
python3 scripts/release/manage.py notes "${GITHUB_REF_NAME#v}" > release-notes.md
