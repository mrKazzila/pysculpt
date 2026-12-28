# pysculpt

A structural linter for Python, written in Rust, that enforces consistent declaration order in modules and classes.

[![Python](https://img.shields.io/badge/python-3.9%2B-blue.svg)](https://pypi.org/project/pysculpt/)
[![PyPI](https://img.shields.io/pypi/v/pysculpt.svg)](https://pypi.org/project/pysculpt/)
[![CI](https://github.com/mrKazzila/pysculpt/actions/workflows/ci.yml/badge.svg)](https://github.com/mrKazzila/pysculpt/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

## Why pysculpt?

When each file puts classes, public functions and internal helpers in a different
order, finding declarations takes extra scanning. pysculpt checks that they follow
a predictable structure, so readers can find public interfaces and implementation
details in consistent places.

It complements general-purpose linters and formatters such as Ruff and Black.
Use it alongside them to enforce your project's declaration order. It reports
structural conflicts; it does not format code or provide autofix.

## Quick start

```bash
uvx pysculpt check .
```

To install a persistent command:

```bash
uv tool install pysculpt
pysculpt check .
```

Installing from PyPI requires Python 3.9 or later.
Native binaries do not require a Python interpreter.

See [Installation](docs/INSTALLATION.md) for other installation options,
platform compatibility and shell completion setup.

## Features

- Check module declarations and class members with two focused rules.
- Configure a canonical order, including groups with equal priority.
- Check nested classes recursively and recognize standard-library Enums.
- Configure projects through `pysculpt.toml` or `pyproject.toml`.
- Analyze source without importing or modifying it; get text or versioned JSON diagnostics.

## Example

With the built-in order, public methods belong before internal helpers. In
`service.py`, this order violates `PSC001`:

```python
class Service:
    def _validate(self): pass
    def run(self): pass
```

Running `pysculpt check service.py --color never` reports:

```text
service.py:3:5: PSC001 'run' (public methods) must precede '_validate' (protected methods, line 2) [Service]
```

The expected order is:

```python
class Service:
    def run(self): pass
    def _validate(self): pass
```

pysculpt only reports the conflict. Review changes manually: moving declarations
can affect Python execution and name binding.

Use `-q` for compact text diagnostics:

```bash
pysculpt check . -q --color never
```

Quiet mode groups violations by file and scope. Processing errors go to stderr.
A clean check produces no output.

## Local cache

Repeated checks reuse completed results for unchanged files when a private user
cache is available. Use `pysculpt check . --no-cache` to bypass it or
`pysculpt clean` to clear it. See [Persistent cache](docs/CONFIGURATION.md#persistent-cache)
for platform locations, custom directories and invalidation.

## Configuration

Built-in defaults apply without a configuration file. To create a complete
`pysculpt.toml`:

```bash
pysculpt init
```

Alternatively, use `[tool.pysculpt]` in `pyproject.toml`. Configure module and class
orders independently, select rules, exclude paths from discovery, or ignore rules
for matching files.

```toml
[tool.pysculpt.lint.per-file-ignores]
"tests/**/*.py" = ["PSC001"]
```

Use a trailing `# pysculpt: noqa: PSC001` to suppress that rule on a declaration's
diagnostic line, or `# pysculpt: noqa` to suppress every rule there. An unindented
standalone directive before the first Python statement applies to the whole file.
pysculpt leaves Ruff, Flake8 and bare `# noqa` comments to their respective linters.
See the [suppression reference](docs/CONFIGURATION.md#diagnostic-suppression)
for syntax, pattern matching and precedence.

## Documentation

- [Installation](docs/INSTALLATION.md)
- [Lint rules and recognition limits](docs/RULES.md)
- [Configuration and CLI usage](docs/CONFIGURATION.md)
- [Style guide](docs/references/STYLEGUIDE.md) and [examples](docs/references/STYLEGUIDE_EXAMPLES.md)
- [JSON output](docs/JSON_OUTPUT.md)

## Project information

[Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) ·
[MIT License](LICENSE) · [Security policy](.github/SECURITY.md) ·
[Code of conduct](.github/CODE_OF_CONDUCT.md)
