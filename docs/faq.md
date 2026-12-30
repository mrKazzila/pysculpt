---
title: pysculpt frequently asked questions
description: Answers about structural linting, Python declaration order, Ruff, custom ordering, CI, source safety, supported syntax, and runtime requirements.
---

# Frequently asked questions

## What is structural linting?

It checks where declarations appear in a module or class. pysculpt recognizes
supported categories and compares their order with configured priority groups.
See [structural linting](guide/structural-linting.md).

## Why does Python declaration order matter?

A predictable layout reduces searching for public interfaces and implementation
helpers. Order can also affect runtime name binding, default values, decorators,
and class body execution. pysculpt checks the agreed layout; it does not prove
that reordering is behaviorally safe.

## Does pysculpt replace Ruff?

No. Use pysculpt alongside Ruff for declaration ordering and Ruff for its linting
and formatting checks. The commands and configurations are independent.
See [pysculpt and Ruff](integrations/ruff.md).

## Can I define my own declaration order?

Yes. Configure complete module and class category groups independently in
`pysculpt.toml` or `[tool.pysculpt]` in `pyproject.toml`. Categories in one group
have equal priority. See [custom ordering](guide/custom-ordering.md).

## Can I integrate pysculpt into CI?

Yes. Run `pysculpt check .` and use its exit code. See the
[GitHub Actions guide](integrations/github-actions.md) and
[pre-commit guide](integrations/pre-commit.md).

## Does pysculpt change application behavior?

`check` reads source without executing imports, running Python, or rewriting
files. It can write a local result cache, which `--no-cache` disables. Other
commands explicitly create configuration or install completions. Manual source
reordering can change behavior and needs review. There is no autofix.

## Which Python syntax and versions are supported?

Installing a wheel requires Python 3.9+. Native binaries run without Python.
Those requirements are separate from source syntax: the pinned Ruff parser targets
Python 3.15 syntax, with focused fixtures for Python 3.9–3.15 features, including
modern type syntax and async declarations. This is the pinned parser's contract,
not a guarantee about every future grammar change or runtime semantic rule.

Explicit lazy absolute imports from `__future__` are rejected as syntax errors,
including in nested bodies. Other compiler-only semantic restrictions are outside
this check.

Only UTF-8 `.py` sources are supported, optionally with a BOM. `.pyi` stubs are
outside discovery. Source size, nesting, complexity, and token limits apply.
See [syntax and limits](RULES.md#supported-syntax-and-resource-limits).

## Why was a declaration not reported?

Unknown declarations are deliberately left unclassified. Ambiguous inheritance,
runtime factories, and unresolved decorators can prevent recognition. Function and
conditional bodies are outside traversal. Names alone do not establish an Enum,
schema, or exception. See the [recognition policy](RULES.md#recognition-policy).

## Can I suppress one line or a whole file?

Yes. Put `# pysculpt: noqa: PSC001` on the declaration's diagnostic line, or
`# pysculpt: noqa` to suppress every rule there. An unindented standalone
directive before the first Python statement applies to the whole file.
`lint.per-file-ignores` suppresses rules for matching paths, including explicit
file arguments. Parsing and processing errors remain visible. Bare `# noqa`
and Ruff or Flake8 directives do not suppress pysculpt diagnostics. See
[diagnostic suppression](CONFIGURATION.md#diagnostic-suppression).

## Can I use stdin?

There is no stdin input mode. Pass Python files or directories to
[`pysculpt check`](reference/cli.md#check).
