---
title: pysculpt CLI reference
description: Complete reference for pysculpt commands, arguments, flags, output formats, completion support, configuration options, and exit codes.
---

# pysculpt CLI reference

Invoke an explicit subcommand: `pysculpt <COMMAND>`. No command defaults to `check`.
`-h` / `--help` is available on the root and every subcommand. Root
`-V` / `--version` prints the installed version. There is no `help` subcommand.

## check

```sh
pysculpt check [OPTIONS] [PATH]...
```

`PATH` accepts files and directories and defaults to `.`. Paths are relative to
the working directory; multiple inputs are sorted and deduplicated. Directories
are searched for `.py` files. An explicit `.pyi` or other unsupported file is an
error. See [file discovery](../CONFIGURATION.md#files-and-discovery).

| Option | Values / default | Behavior |
| --- | --- | --- |
| `--color` | `auto` (default), `always`, `never` | Controls terminal colors for text output. |
| `--output-format` | `text` (default), `json` | Selects the reporter. JSON is schema version 1. |
| `-q`, `--quiet` | Off by default | Compact text grouped by file and scope; no excerpts or summaries. Conflicts with JSON. |
| `--config FILE` | Discovery by default | Loads one explicit TOML configuration instead of searching ancestors. |
| `--no-cache` | Off by default | Bypasses persistent cache reads and writes. |
| `--cache-dir DIR` | Platform user cache | Chooses the cache base; relative to the working directory. |
| `--select` | `PSC001`, `PSC002` | Replaces the configured selection; repeatable and comma-separated. |
| `--ignore` | `PSC001`, `PSC002` | Replaces the configured ignored list; repeatable and comma-separated. Ignore wins. |

```sh
pysculpt check src/ tests/ --color never
pysculpt check . --select PSC001,PSC002 --ignore PSC002
pysculpt check . --select PSC001 --select PSC002
pysculpt check . --output-format json --no-cache
```

Rule IDs are case-sensitive. Selecting no rules does not disable file discovery,
reads, parsing, or processing errors. CLI selection still honors configured
`lint.per-file-ignores` and `# pysculpt: noqa` source directives. See
[diagnostic suppression](../CONFIGURATION.md#diagnostic-suppression) for matching
and precedence. There is no fix, format, stdin, or watch mode.

### Output formats

Text writes violations and counts to stdout and processing errors to stderr.
`--quiet` omits summaries and produces no output on a clean check, including
empty discovery. Module diagnostics use `<module>` in quiet output.

JSON emits one object on stdout, including configuration and processing failures,
without terminal colors or a text summary. The fields are `schema_version`,
`summary`, `violations`, and `errors`. See the [JSON contract](../JSON_OUTPUT.md)
for coordinates, ordering, schema evolution, and errors that happen before dispatch.
Clap argument errors, help, and version retain text output even when JSON was requested.

### Exit codes

| Code | Meaning |
| --- | --- |
| `0` | No enabled structural violations or processing errors; empty discovery also succeeds. |
| `1` | Enabled structural violations. |
| `2` | Argument, configuration, or processing errors. Takes priority over violations. |

## init

```sh
pysculpt init [--pyproject] [--stdout]
```

| Invocation | Result |
| --- | --- |
| `pysculpt init` | Creates `./pysculpt.toml` exclusively; never overwrites. |
| `pysculpt init --pyproject` | Appends defaults to an existing `./pyproject.toml`; never merges pysculpt settings. |
| `pysculpt init --stdout` | Prints standalone TOML without touching project files. |
| `pysculpt init --pyproject --stdout` | Prints namespaced TOML without touching project files. |

The mode is explicit; existing files do not select it. There are no additional
positional arguments. See [initialization guarantees](../CONFIGURATION.md#initialization),
including permission checks, conflict handling, size limits, and concurrent writers.

## rules and explain

```sh
pysculpt rules
pysculpt explain PSC001
pysculpt explain PSC002
```

`rules` lists supported rule IDs, names, and descriptions. `explain RULE` prints
offline rule help. The only rule arguments are `PSC001` and `PSC002`. Neither
command loads project configuration or analyzes Python. Invalid IDs exit 2.

## clean

```sh
pysculpt clean [--cache-dir DIR]
```

Clears reserved pysculpt cache entries under the selected base. Without the option,
uses the platform user cache. An absent cache succeeds without changes. Unsafe
cache paths can return exit 2. See [persistent cache](../CONFIGURATION.md#persistent-cache).

## completions

```sh
pysculpt completions <SHELL>
```

Writes a completion script to stdout. Supported values: `bash`, `elvish`, `fish`,
`powershell`, and `zsh`. Does not install it or edit shell startup files.

## install-completions

```sh
pysculpt install-completions [--shell SHELL] [--yes]
```

`--shell` accepts `bash`, `zsh`, or `fish`; otherwise detects from `SHELL`.
`--yes` accepts bash/zsh startup-file changes without prompting. The installer
updates a completion script and, when needed, a marked startup-file block.
Fish loads its completion file automatically. See [shell completion](../INSTALLATION.md#shell-completion)
for ownership checks and manual loading commands. There is no uninstall subcommand.
