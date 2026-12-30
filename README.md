# pysculpt

A structural linter for Python, written in Rust, that enforces consistent
**declaration order in modules and classes**. It helps readers find public
interfaces and internal helpers in predictable places.

pysculpt complements Ruff and formatters. It reports structural conflicts
without importing, executing, or rewriting Python source.

## Install and run

```sh
uvx pysculpt check .
```

For a persistent command:

```sh
uv tool install pysculpt
pysculpt check .
```

PyPI installation requires Python 3.9+. Native GitHub release binaries run without
Python. See [installation and platform requirements](https://mrkazzila.github.io/pysculpt/INSTALLATION/).

## Example

The default class order puts public methods before internal helpers:

```python
class Service:
    def run(self): pass
    def _validate(self): pass
```

Reversing these methods produces `PSC001`. Module declaration order is checked by
`PSC002`. Both rules are enabled by default; configure category groups, rule
selection, and exclusions in `pysculpt.toml` or `pyproject.toml`.

Run `pysculpt init` to create a `pysculpt.toml` prefilled with the default lint
rules and declaration order for modules and classes. To preview it first, run
`pysculpt init --stdout`.

Use `# pysculpt: noqa: PSC001` on a declaration's diagnostic line, or configure
`lint.per-file-ignores` for matching paths. See
[diagnostic suppression](https://mrkazzila.github.io/pysculpt/CONFIGURATION/#diagnostic-suppression)
for file-wide directives, pattern matching, and precedence.

pysculpt reports conflicts without autofix. Review manual reordering carefully:
changing declaration order can affect execution and name binding.

## Documentation

[Get started](https://mrkazzila.github.io/pysculpt/getting-started/quick-start/) ·
[User guide](https://mrkazzila.github.io/pysculpt/guide/structural-linting/) ·
[Rules](https://mrkazzila.github.io/pysculpt/rule-reference/) ·
[CLI reference](https://mrkazzila.github.io/pysculpt/reference/cli/) ·
[Configuration](https://mrkazzila.github.io/pysculpt/CONFIGURATION/) ·
[llms.txt](https://mrkazzila.github.io/pysculpt/llms.txt)

## Contributing and license

See [Contributing](CONTRIBUTING.md), [Changelog](CHANGELOG.md),
[Security policy](.github/SECURITY.md), and
[Code of conduct](.github/CODE_OF_CONDUCT.md). Licensed under the [MIT License](LICENSE).
