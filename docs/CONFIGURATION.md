---
title: pysculpt configuration reference
description: Complete pysculpt TOML settings, defaults, configuration discovery and precedence, exclusions, initialization, file discovery, and local cache behavior.
---

# Configuration and file discovery

## Configuration files and options

For a tutorial, start with [configure a project](getting-started/configuration.md).
The [CLI reference](reference/cli.md) covers commands, output, and exit codes.

Use standalone `pysculpt.toml` or the `tool.pysculpt` namespace in `pyproject.toml`.
Every section and option is optional; unknown fields are rejected within the
pysculpt configuration. There are no configuration inheritance or environment
variable overrides for the order and rule lists.

| Standalone key | pyproject.toml key | Type | Default |
| --- | --- | --- | --- |
| `exclude` | `tool.pysculpt.exclude` | Array of strings | `[]`; adds recursive discovery exclusions. |
| `lint.select` | `tool.pysculpt.lint.select` | Array of rule ID strings | `["PSC001", "PSC002"]` |
| `lint.ignore` | `tool.pysculpt.lint.ignore` | Array of rule ID strings | `[]` |
| `lint.per-file-ignores` | `tool.pysculpt.lint.per-file-ignores` | Table mapping glob strings to arrays of rule ID strings | `{}`; suppresses rules for matching files. |
| `module.order` | `tool.pysculpt.module.order` | Array of nonempty arrays of category strings | [Built-in module groups](references/STYLEGUIDE.md#5-complete-built-in-canonical-order-configuration). |
| `class.order` | `tool.pysculpt.class.order` | Array of nonempty arrays of category strings | [Built-in class groups](references/STYLEGUIDE.md#5-complete-built-in-canonical-order-configuration). |

`module`, `class`, and `lint` must be tables. Category identifiers are
case-sensitive. The [category reference](references/STYLEGUIDE.md) defines all 11
module and 14 class categories. [Module structure](guide/module-structure.md#supported-module-categories)
and [class structure](guide/class-structure.md#supported-class-categories) list
identifiers by default group. Each explicit order must include every category for
its scope exactly once. An omitted order uses that scope's built-in default.

Configuration does not set output format, color, quiet mode, or cache options;
use [CLI flags](reference/cli.md#check) for those settings.

## Persistent cache

Checks use a private cache by default when one is available. Each invocation still validates
configuration, discovers files, and opens and reads the original source bytes.
A hit skips the parser worker and structural analysis for that file. Both clean
results and structural violations are reusable. Processing failures are checked
again on the next run.

| Platform | Default cache base |
| --- | --- |
| macOS | `~/Library/Caches/pysculpt/` |
| Linux | `$XDG_CACHE_HOME/pysculpt/` or `~/.cache/pysculpt/` |
| Windows | `%LOCALAPPDATA%/pysculpt/cache/` |

Use `pysculpt check . --no-cache` to disable reads and writes for one invocation.
Use `pysculpt check . --cache-dir DIR` to choose another base. A relative path
is resolved from the working directory.
`pysculpt clean` clears the default cache. Use `pysculpt clean --cache-dir DIR`
for a custom one. Cleanup only touches reserved cache entries within the private
pysculpt namespace under that base. An absent cache is a successful no-op.
An unsafe cache directory can cause cleanup to exit 2.

Results depend on the exact source bytes, the discovered file path, the effective
class and module orders and selected rules, the effective per-file ignores, the
analyzer executable, and the cache record format. Changing a source directive
changes the bytes. Changing which enabled rules a path ignores changes its key.
Renaming or moving a file causes a miss. Existing cache record formats are
unchanged. The executable fingerprint invalidates results written by older
binaries. Text, quiet, JSON and color settings share entries. Source excerpts are rebuilt from the bytes read during
the current invocation.

The cache keeps up to 16,384 violation slots of up to 32 KiB each, a clean-result
index holding up to 8,192 keys (256 KiB plus 40 bytes), and one staging file.
Clean results are collected in bounded memory and published once as the cache
closes. Concurrent publishers merge their keys under the writer lock. A warm
run that adds no clean keys leaves that index untouched. An interrupted process
can lose pending cache additions. A full clean index evicts keys in hash order.
Each lookup probes at most four adjacent slots to retain colliding results.
A full probe sequence evicts its first slot. Files whose records exceed the per-entry
limit are checked again. Invalid records and unsafe or inaccessible directories
cause ordinary uncached checks. Use a user-controlled local cache directory.

## Initialization

Select the format explicitly; existing files never select a mode automatically.
Both formats are generated from the same typed built-in canonical order, including
all 25 categories, equal-priority groups, both rules, select/ignore and exclusions.

| Command | Behavior |
|---|---|
| `pysculpt init` | Exclusively create ./pysculpt.toml; never overwrite. |
| `pysculpt init --pyproject` | Append defaults to the existing ./pyproject.toml. |
| `pysculpt init --stdout` | Print standalone TOML only; no file changes. |
| `pysculpt init --pyproject --stdout` | Print namespaced TOML only; no file changes. |

Standalone tables are `[lint]`, `[module]`, `[class]`, with root-level `exclude`.
Namespaced output uses `[tool.pysculpt]` and `[tool.pysculpt.lint]`,
`[tool.pysculpt.module]`, `[tool.pysculpt.class]`.
Both stdout modes work without any configuration files, with malformed TOML,
and when pysculpt settings already exist. They do not inspect project files.

### Updating pyproject.toml

The file must already exist in the current working directory. No ancestor file
is searched or modified, and no new pyproject is created. The command refuses:

- Invalid TOML, invalid UTF-8, a non-regular file or symbolic link.
- Existing or updated content exceeding 1 MiB.
- Any existing tool.pysculpt value, including empty tables, nested tables,
  dotted keys, inline tables and non-table values.
- Namespace conflicts, such as a scalar/array `tool` or a closed inline `tool`
  table that cannot be extended by appended TOML table declarations.
- Any local pysculpt.toml entry, including directories and broken symlinks.
- Read-only files, unavailable write access/locks, or permissions that cannot be
  preserved safely.

Errors return exit 2 with an explanation on stderr. There is no force, merge,
migration or interactive mode. To resolve a conflict, choose the intended
configuration manually or use --stdout to review defaults in your editor.

All original bytes remain an unchanged prefix: comments, whitespace, unrelated
settings and table order are preserved. A separator newline is added when needed.
The appended block uses CRLF for consistently CRLF input, otherwise LF. Mixed
original line endings remain untouched. Existing content is never reserialized.
The entire candidate document is validated by the same TOML/schema loader as
`check` before any temporary file is written.

A temporary file is created in the target directory, written and synchronized,
then atomically replaces the target. Validation and pre-write failures leave the
original byte-for-byte unchanged. Temporary files are cleaned up on ordinary
errors. The original is never truncated. Unix mode bits, owner and group are
preserved; files with extended ACLs or incompatible replacement ownership are
refused rather than weakening permissions. On Windows, ReplaceFileW is used
without flags that ignore ACL preservation errors. Read-only Windows files are
refused. These guarantees do not include retaining inode identity, hard-link
relationships, arbitrary Unix extended attributes or original modification times.

### Concurrent writers and failures

On Unix, initialization also locks the project directory across replacement to serialize cooperating initializers.
The command holds a nonblocking file lock and rechecks file identity, bytes,
size, modification time and supported permissions immediately before replacement.
It also rechecks absence of a local standalone file. Detected changes or lock
conflicts return exit 2 and ask the user to retry.

There is no portable compare-and-swap rename across unrelated editors. On Unix,
locks are advisory; a writer that ignores the lock, replaces the pathname, changes
permissions, or creates pysculpt.toml in the final check-to-replacement interval
can still race. Avoid editing project configuration concurrently. Atomic
visibility is not a power-loss recovery guarantee; the containing directory is
not fsynced, and abrupt termination can leave a temporary file. Extended ACL
handling and Windows replacement must be confirmed by their native CI jobs.

## Discovery and precedence


Each invocation uses one file for all input paths. Starting at the working directory, pysculpt checks each directory up to the filesystem root. In each directory it prefers `pysculpt.toml`, then looks for `[tool.pysculpt]` in `pyproject.toml`. A valid `pyproject.toml` without that namespace is skipped. A malformed or unreadable candidate stops the check, including a malformed `pyproject.toml` with unrelated content. Other namespaces in a valid `pyproject.toml` are ignored. If no file applies, both orders and rules use their built-in defaults.

Use `--config FILE` to bypass discovery. Relative paths start at the working directory. A file named `pyproject.toml` must contain `tool.pysculpt`. Other `.toml` files use the standalone layout. A missing, unreadable, unsupported or invalid explicit file ends the check with exit 2. Invalid settings in a discovered file also end the check with exit 2. In text mode errors go to stderr and identify the file; JSON mode includes them in the errors array.

The CLI reads at most 1 MiB of configuration content plus one byte to detect
oversized files. The size limit also applies to a pyproject checked during
discovery before the CLI determines whether it contains `tool.pysculpt`.

The following `pyproject.toml` moves public functions before regular classes and puts factory methods immediately after initializers.

```toml
[tool.pysculpt]
exclude = ["migrations/**", "generated/"]

[tool.pysculpt.lint]
select = ["PSC001", "PSC002"]
ignore = []

[tool.pysculpt.module]
order = [
    ["imports"],
    ["constants", "type-aliases", "exceptions"],
    ["enums"],
    ["schemas"],
    ["public-functions"],
    ["classes"],
    ["protected-functions", "private-functions"],
    ["main-guard"],
]

[tool.pysculpt.class]
order = [
    ["class-variables", "constants", "slots", "enum-members"],
    ["nested-classes"],
    ["initializers", "post-initializers"],
    ["classmethods", "staticmethods"],
    ["dunder-methods"],
    ["properties"],
    ["public-methods"],
    ["protected-methods", "private-methods"],
]
```

In `pysculpt.toml`, place `exclude` at the root and use `[lint]`, `[module]` and `[class]` for the tables. Each explicit order must list every category for its scope exactly once, in nonempty groups. Categories in the same group have equal priority. An omitted order uses the built-in groups for that scope. The class order applies to nested classes and recognized Enums. Unknown settings, invalid types, and unknown, wrong-scope, repeated or missing categories are configuration errors.

The only rule IDs are `PSC001` and `PSC002`, both selected by default. Configuration `select` replaces that default. Configuration `ignore` defaults to an empty list. CLI `--select` and `--ignore` each replace their corresponding configured list. Comma-separated IDs and repeated instances of the same CLI option accumulate within that option. Duplicate IDs count once. Ignore takes precedence over selection. Use `select = []` or ignore both rules to suppress all lint diagnostics. Input discovery, file reads and parse errors still occur.

### Exclusion patterns

`exclude` adds case-sensitive gitignore-style globs to recursive discovery. An unanchored basename such as `generated/` matches at any depth. A leading slash anchors a pattern to the configuration file's directory. A slash inside a pattern also makes the pattern relative to that directory. A trailing slash matches directories only. Use `*` for any characters within a path component, `?` for one character, brackets for character classes, and `**` to span directories. For example, `migrations/**` excludes the contents below the root-level `migrations` directory. Outside the configuration directory's tree, only unanchored basename patterns apply.

Matching directories are pruned, including when a directory is passed below a matching ancestor. Configuration exclusions apply alongside built-in exclusions and ignore files. Invalid globs, blank entries, negations and comment entries are configuration errors. An explicitly supplied Python file still bypasses recursive exclusions.

### Diagnostic suppression

`lint.ignore` disables selected rules for the entire invocation.
`lint.per-file-ignores` suppresses rules for matching Python files, including
explicit inputs. Source directives apply to one file or to one physical line.
`exclude` prunes paths from recursive discovery. A file with suppressed
violations is still read and analyzed, counts as checked on success, and can
produce processing errors.

In `pyproject.toml`:

```toml
[tool.pysculpt.lint]
ignore = ["PSC002"]

[tool.pysculpt.lint.per-file-ignores]
"tests/**/*.py" = ["PSC001"]
"**/__init__.py" = ["PSC002"]
"migrations/**/*.py" = ["PSC001", "PSC002"]
```

In `pysculpt.toml`, use the same keys under `[lint]` and
`[lint.per-file-ignores]`. Each key uses the
[exclusion glob syntax](#exclusion-patterns), anchored where applicable to the
directory containing the selected configuration. Matchers operate on the
normalized file path. Outside that directory tree, only unanchored basename
patterns apply. Patterns ending in a slash match directories, so they have no
effect here. Use `generated/**` to match files beneath a directory. All matching
entries contribute their rules. Empty arrays are valid and contribute no rules.
Invalid patterns, unknown rule IDs and values other than arrays of rule IDs
are configuration errors.

Use `# pysculpt: noqa` for all rules or `# pysculpt: noqa: PSC001, PSC002` for
a comma-separated list. A trailing directive applies to the physical line
where the diagnostic starts. An unindented standalone directive before the
first Python statement applies to the whole file, including nested classes.
Blank lines, ordinary comments, a shebang and the encoding declaration may
precede it. A module docstring starts the module's statements. Multiple header
directives combine, with a blanket directive suppressing all rules. See
[examples and directive parsing details](RULES.md#suppressing-diagnostics).

The default rule selection is resolved through `lint.select` and `lint.ignore`
first. CLI `--select` and `--ignore` each replace the corresponding configured
list. Matching per-file ignores, header directives, and inline directives then
suppress remaining diagnostics in that order. Explicit CLI selection still
honors these suppressions.

## Files and discovery

- Pass any number of files and directories. Relative paths start at the working directory. Directories are searched recursively for regular files with the case-sensitive extension `.py`. An explicit unsupported file, including a `.pyi` stub, is an input error.
- Directory walks apply hierarchical `.gitignore` and `.ignore` rules, including in trees without a Git repository. Global Git excludes and `.git/info/exclude` are disabled. Hidden entries are skipped by default. An explicit directory starts a new walk.
- Walks prune directories named `.git`, `.venv`, `venv`, `__pycache__`, `.ruff_cache`, `.mypy_cache`, `.pytest_cache`, and `node_modules`, and directories containing a regular `pyvenv.cfg`. An explicitly supplied regular `.py` file bypasses these filters and ignore rules.
- Recursive walks skip symbolic links. An explicit file link is accepted when both the link and its resolved regular target have a `.py` extension. Diagnostics use the resolved target. An explicit directory link or broken link is an input error.
- Overlapping inputs are deduplicated by canonical path. On Unix and Windows, physical file identity also merges hard links. The first path in sorted display-path order represents each file. Paths beneath the working directory are displayed relative to it, others as absolute paths.



## Check resource limits

Discovery retains up to 32,768 entries. The checker budgets 32 MiB for
diagnostic records and checks a five-minute deadline between operations.
These are application limits. A blocking filesystem call or an in-flight
worker request can finish after the deadline. On exhaustion, the CLI reports
the partial results and exits with code 2. JSON includes the reason in
`errors`; `discovered_files` counts identified files and `failed_files`
includes discovered files whose checks did not finish.

See [supported syntax and resource limits](RULES.md#supported-syntax-and-resource-limits)
for per-file limits and parser worker isolation.
