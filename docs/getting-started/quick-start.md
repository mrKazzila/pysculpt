---
title: Check your first Python file
description: Install pysculpt, reproduce a class declaration order diagnostic, and make your first successful linting run.
---

# Check your first Python file

[Install pysculpt](../INSTALLATION.md), then confirm the command is on your PATH:

```sh
pysculpt --version
```

## Find an ordering conflict

Save this as `service.py`:

<!-- pysculpt-example: exit=1 rules=PSC001 -->
```python
class Service:
    def _validate(self): pass
    def run(self): pass
```

Run the check:

```sh
pysculpt check service.py --color never
```

The diagnostic identifies `run` on line 3 and cites `_validate` on line 2:

```text
service.py:3:5: PSC001 'run' (public methods) must precede '_validate' (protected methods, line 2) [Service]
```

The command exits with code **1** because the file contains a structural violation.
The built-in order puts public methods before protected methods.

## Make a successful run

Change the declaration order manually:

<!-- pysculpt-example: exit=0 rules=none -->
```python
class Service:
    def run(self): pass
    def _validate(self): pass
```

```sh
pysculpt check service.py --quiet --color never
```

This exits **0** with no output. Quiet mode is useful when you only need
diagnostics. An error reading or parsing a file exits **2**, even if rules are
disabled. pysculpt does not execute this example or modify the file.

## Check a project

```sh
pysculpt check .
pysculpt check src/ tests/
pysculpt check . --output-format json
```

Directories are searched recursively for `.py` files. `.gitignore`, `.ignore`,
built-in exclusions, and configured exclusions affect directory walks. Explicit
Python file arguments bypass those exclusions. Stubs (`.pyi`) are not supported.

Both rules are enabled without a configuration file. Next,
[configure a project](configuration.md) or inspect the [default order](../references/STYLEGUIDE.md).
