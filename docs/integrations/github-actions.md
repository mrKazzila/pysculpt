---
title: Check Python declaration order in GitHub Actions
description: Add a read-only pysculpt CI check using a published PyPI wheel, pinned GitHub Actions, and meaningful exit codes.
---

# Check Python declaration order in GitHub Actions

Create `.github/workflows/structure.yml` in your Python project:

```yaml
name: Python structure
on: [push, pull_request]
permissions:
  contents: read
jobs:
  pysculpt:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@fbc6f3992d24b796d5a048ff273f7fcc4a7b6c09 # v5
        with:
          persist-credentials: false
      - uses: actions/setup-python@ece7cb06caefa5fff74198d8649806c4678c61a1 # v6
        with:
          python-version: '3.12'
      - run: |
          python -m pip install --only-binary=:all: pysculpt==0.3.0
      - run: pysculpt check . --color never
```

The example pins a published release on a supported wheel platform. Update the
version deliberately, or install the version in your existing project lockfile.
It needs no write token, imports no checked Python, and modifies no source files.

## Interpret results

Exit code 0 means no enabled violations or processing errors. Exit 1 means structural
violations; exit 2 means argument, configuration, or processing errors. Let either
nonzero status fail the job. Empty discovery succeeds, so select input paths carefully.

Run from the project root for predictable [configuration discovery](../CONFIGURATION.md#discovery-and-precedence).
If the configuration lives elsewhere, specify `--config FILE`. For monorepos,
run separate invocations with the intended working directories/configurations.

## Machine-readable results

```sh
pysculpt check . --output-format json > pysculpt-report.json
```

The command retains its nonzero exit status when it finds problems. Consumers
must check `schema_version` and handle both `violations` and `errors`; see the
[JSON contract](../JSON_OUTPUT.md). JSON is not SARIF and does not create GitHub
code-scanning annotations. Do not mask failures with an unconditional success.

Run [Ruff](ruff.md) in separate steps for its own linting and formatting checks.
