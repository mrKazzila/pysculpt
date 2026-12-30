---
title: Enforce Python declaration order with pre-commit
description: Configure a repository-local pre-commit hook that installs published pysculpt wheels and checks changed Python files without rewriting them.
---

# Enforce Python declaration order with pre-commit

Use a [repository-local hook](https://pre-commit.com/#repository-local-hooks).
pysculpt does not currently ship a remote `.pre-commit-hooks.yaml` manifest.
The hook below installs the published PyPI package in pre-commit's Python environment:

```yaml
repos:
  - repo: local
    hooks:
      - id: pysculpt
        name: pysculpt declaration order
        entry: pysculpt check
        language: python
        additional_dependencies: [pysculpt==0.3.0]
        files: '\.py$'
        types: [file]
        require_serial: true
```

Save this in `.pre-commit-config.yaml`. The example pins an available release;
update it deliberately when adopting a newer version. Use Python 3.9+ on a
[supported wheel platform](../INSTALLATION.md), and install pre-commit using its
[installation instructions](https://pre-commit.com/#installation).

```sh
pre-commit install
pre-commit run pysculpt --all-files
```

The normal Git hook checks changed files. `--all-files` checks all tracked files
matching the hook filters. Structural violations fail the hook; source is never
rewritten.

## Exclude generated files in the hook

pre-commit passes filenames explicitly. Explicit `.py` files bypass pysculpt's
recursive exclusions and ignore rules. Set an `exclude` regex on the hook to
skip paths there, for example:

```yaml
# Add this key to the hook mapping above:
exclude: '^(generated/|migrations/)'
```

This is a pre-commit regular expression, not a pysculpt glob. Configuration still
loads from the working directory, normally the repository root. Keep an independent
[CI check](github-actions.md) for complete directory-based discovery if needed.
