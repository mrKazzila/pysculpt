---
title: Python declaration order with pysculpt
description: Make Python modules and classes easier to navigate with consistent declaration order. Install pysculpt and check your first file.
---

# pysculpt

**Consistent declaration order for Python modules and classes.**

pysculpt is a structural linter written in Rust. It checks where declarations
appear so readers can find public interfaces, class members, and internal helpers
in predictable places.

[Get started](getting-started/quick-start.md){ .md-button .md-button--primary }
[View on GitHub](https://github.com/mrKazzila/pysculpt){ .md-button }

## Install and run

```sh
uv tool install pysculpt
pysculpt check .
```

Installing from PyPI requires Python 3.9 or later. [Native release
binaries](INSTALLATION.md#github-releases) run without Python. You can also try
`uvx pysculpt check .` without a persistent installation.

## Put public methods where readers expect them

Under the built-in order, public methods precede internal helpers.

Before: `PSC001` reports `run`, which follows the protected method `_validate`.

<!-- pysculpt-example: exit=1 rules=PSC001 -->
```python
class Service:
    def _validate(self):
        pass

    def run(self):
        self._validate()
```

After: the same declarations follow the built-in order.

<!-- pysculpt-example: exit=0 rules=none -->
```python
class Service:
    def run(self):
        self._validate()

    def _validate(self):
        pass
```

pysculpt reports conflicts; it never moves declarations. Review manual changes
carefully because declaration order can affect execution and name binding.

## Check structure alongside your existing tools

- **Two focused rules:** [class member order](rule-reference/psc001.md) and
  [module member order](rule-reference/psc002.md), including direct nested classes.
- **Your project's order:** configure complete category groups, including
  [equal priorities](guide/custom-ordering.md#equal-priority-groups).
- **Read-only analysis:** no imports, execution, formatting, or type checking.
- **Project workflows:** TOML configuration, path exclusions, text and versioned
  JSON diagnostics, a local result cache, and CI integration.

Use [Ruff](integrations/ruff.md) for its linting and formatting checks and pysculpt
for declaration ordering. They have separate configurations and responsibilities.

## Explore the documentation

- [Quick start](getting-started/quick-start.md): your first failing and passing check.
- [Structural linting](guide/structural-linting.md): what is checked and why.
- [Module structure](guide/module-structure.md) and [class structure](guide/class-structure.md).
- [Configuration reference](CONFIGURATION.md) and [CLI reference](reference/cli.md).
- [Pre-commit](integrations/pre-commit.md) and [GitHub Actions](integrations/github-actions.md).
- [FAQ](faq.md): syntax support, adoption, and limitations.
