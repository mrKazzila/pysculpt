---
title: Structural linting with pysculpt and Ruff
description: Run pysculpt alongside Ruff to check Python declaration order while keeping linting, formatting, and configuration responsibilities separate.
---

# Structural linting with pysculpt and Ruff

pysculpt complements [Ruff](https://docs.astral.sh/ruff/). Ruff supplies its lint
rules and formatter; pysculpt checks the order of supported declarations in modules
and classes. Install each command in your development environment:

```sh
uv add --dev pysculpt ruff
uv run ruff check .
uv run ruff format --check .
uv run pysculpt check .
```

Use your project lockfile to retain approved versions. Run the commands as separate
CI steps so failures from each tool remain visible.

## Independent configuration

Both tools can use `pyproject.toml`, under separate namespaces:

```toml
[tool.ruff]
line-length = 88

[tool.pysculpt.lint]
select = ["PSC001", "PSC002"]
```

Ruff settings do not configure pysculpt. pysculpt does not sort imports within
their category or format whitespace. Run Ruff's own checks for those tasks.
pysculpt's use of Ruff parser crates is an implementation detail; it does not
make pysculpt a Ruff plugin or share Ruff rule IDs.

Suppression comments are independent too. Bare `# noqa`, `# ruff: noqa`, and
`# flake8: noqa` do not suppress pysculpt diagnostics. Use
`# pysculpt: noqa: PSC001` on the declaration's diagnostic line, or configure
`tool.pysculpt.lint.per-file-ignores` for matching paths. See
[diagnostic suppression](../CONFIGURATION.md#diagnostic-suppression).

## Agree on a project layout

Start with pysculpt defaults, or [customize the category groups](../guide/custom-ordering.md)
to match your codebase. Each tool applies its own discovery and exclusions. In
particular, explicit `.py` file arguments to pysculpt bypass recursive exclusions;
this matters in [pre-commit](pre-commit.md).

For automation, see [checking declaration order in GitHub Actions](github-actions.md).
