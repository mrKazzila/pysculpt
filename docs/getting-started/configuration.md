---
title: Configure a Python project
description: Start with pysculpt defaults, choose standalone TOML or pyproject.toml, and understand configuration discovery and rule selection.
---

# Configure a Python project

Start with the built-in order and both rules. Run from your project root so
configuration discovery and relative paths are predictable.

## Choose a configuration file

For a Python project with an existing `pyproject.toml`, add:

```toml
[tool.pysculpt.lint]
select = ["PSC001", "PSC002"]
```

This is a minimal initial configuration. Omitted settings use defaults. To review
the complete defaults before editing, run:

```sh
pysculpt init --pyproject --stdout
```

If the file already exists and has no pysculpt settings, `pysculpt init
--pyproject` appends the full defaults. It refuses to merge or overwrite existing
settings. It also refuses a local `pysculpt.toml` to avoid a hidden configuration.

For a separate file, `pysculpt init` creates a `pysculpt.toml` prefilled with the
default lint rules and declaration order for modules and classes in the current
directory. It refuses to overwrite an existing file. Preview the defaults with
`pysculpt init --stdout`. A minimal standalone configuration is:

```toml
[lint]
select = ["PSC001", "PSC002"]
```

Choose one format. Do not copy standalone tables into `pyproject.toml` without
the `tool.pysculpt` prefix.

## Understand discovery

Starting at the **working directory**, pysculpt searches each ancestor. In each
directory it prefers `pysculpt.toml`, then `[tool.pysculpt]` in `pyproject.toml`.
One file configures the whole invocation; configuration is not merged per input
file. Invalid candidates stop discovery with an error.

```sh
pysculpt check src/ --config pysculpt.toml
```

An explicit configuration bypasses discovery. Relative paths start at the working
directory. A valid `pyproject.toml` without pysculpt settings is skipped during
discovery but is an error when selected explicitly.

## Exclude generated paths and select rules

```toml
[tool.pysculpt]
exclude = ["generated/", "migrations/**"]

[tool.pysculpt.lint]
select = ["PSC001", "PSC002"]
ignore = []
```

Exclusions apply to recursive discovery, alongside ignore files. An explicit `.py`
file still gets checked. The CLI can replace each configured rule list:

```sh
pysculpt check . --select PSC001
```

Configured ignores still apply; ignoring wins over selection.

## Suppress specific diagnostics

To keep checking files while allowing selected ordering exceptions, use per-file
ignores in `pyproject.toml`:

```toml
[tool.pysculpt.lint.per-file-ignores]
"tests/**/*.py" = ["PSC001"]
"**/__init__.py" = ["PSC002"]
```

In standalone `pysculpt.toml`, use `[lint.per-file-ignores]`. Patterns are relative
to the configuration directory where applicable; all matching entries combine.
These settings also apply to explicitly supplied files.

For one declaration, put a directive on the line where its diagnostic starts:

<!-- pysculpt-example: exit=0 rules=none -->
```python
class Service:
    def _prepare(self): pass
    def run(self): pass  # pysculpt: noqa: PSC001
```

Use `# pysculpt: noqa` for all rules. An unindented standalone directive before
the first Python statement suppresses matching diagnostics throughout the file.
Suppression keeps parsing and processing errors active, and explicit CLI
selection still honors it. See [diagnostic suppression](../CONFIGURATION.md#diagnostic-suppression)
for full syntax and precedence.

Use the complete
[configuration reference](../CONFIGURATION.md) for options, validation,
precedence, glob semantics, initialization guarantees, and cache settings. To
change category positions, follow [custom ordering](../guide/custom-ordering.md).
