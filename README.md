# pysculpt

A Python structural linter written in Rust. pysculpt checks declaration order in
modules and classes so that public interfaces, types and implementation details
appear in predictable places. It reports conflicts without importing Python
modules, executing application code or modifying source files.

pysculpt complements Ruff, Black and other general-purpose tools. It uses pinned
Ruff parser crates, but implements its own structural classification and two
ordering rules. Formatting, automatic reordering and autofix are not supported.

## Install

After publication, run:

```sh
uvx pysculpt check .
```

See the [installation guide](docs/INSTALLATION.md) for PyPI installation and
native GitHub Release downloads.

## Quick start

```bash
pysculpt check .
pysculpt check src/ tests/
pysculpt check src/service.py --color never
pysculpt check . --output-format json
pysculpt rules
pysculpt explain PSC001
pysculpt explain PSC002
pysculpt init                       # exclusively creates pysculpt.toml
pysculpt init --pyproject           # appends to existing ./pyproject.toml
pysculpt init --stdout              # prints standalone defaults
pysculpt init --pyproject --stdout  # prints namespaced defaults
pysculpt --help
pysculpt --version
```

## Shell completion

After installing `pysculpt`, run this once to set up Tab completion for your
current shell:

```bash
pysculpt install-completions
```

The installer detects bash, zsh or fish from `SHELL`. Use `--shell bash`,
`--shell zsh` or `--shell fish` to select one explicitly. For bash and zsh it
asks before adding a marked block to `~/.bashrc` or `~/.zshrc`; fish loads its
completion file automatically. Run `pysculpt install-completions --yes` to
accept the startup-file change without a prompt. Re-running the command updates
the completion script without adding another block. Open a new shell afterward.

On Unix, the installer requires the selected user directory and completion
subdirectories to be owned by the current user with group and other write bits
cleared. It refuses symbolic links at the startup file or script destination.

For package managers and manual setup, `pysculpt completions <shell>` prints
the script to stdout. For example, to load it only in the current session:

```bash
# zsh (after compinit)
eval "$(pysculpt completions zsh)"

# bash
source <(pysculpt completions bash)

# fish
pysculpt completions fish | source
```

The generated script completes subcommands, options, fixed values such as rule
IDs, and file paths.

`check` defaults to the current directory and text output. Multiple inputs are
sorted and deduplicated. `rules`, `explain`, standalone `init` and both stdout
modes work beside malformed project configuration. `init` never overwrites an
existing standalone file. `init --pyproject` requires a valid, existing regular
pyproject.toml in the current directory and refuses existing pysculpt settings,
conflicting namespaces, symlinks or a local pysculpt.toml. It appends defaults
without reformatting unrelated content, validates the result and atomically
replaces the file while preserving supported permissions. Both stdout modes
only print TOML. See [initialization safety and concurrency limits](docs/CONFIGURATION.md#initialization).

## Rules

| ID | Name | Checks |
|---|---|---|
| PSC001 | class-member-order | Direct members of each class, including nested classes and recognized Enums. |
| PSC002 | module-member-order | Direct declarations of a module. |

Invalid under the built-in order:

```python
def main(): pass
class Service:
    def _validate(self): pass
    def run(self): pass
```

Valid under the built-in order:

```python
class Service:
    def run(self): pass
    def _validate(self): pass

def main(): pass
```

These demonstrate ordering only: moving declarations can change Python execution
and name binding. Each violation identifies the offending declaration and the
preceding declaration that establishes the conflict. Equal-priority groups permit
either order. Unknown statements do not reset the preceding rank.

[The style guide](docs/references/STYLEGUIDE.md) is normative for all 11 module and
14 class categories and built-in groups. See [recognition limits](docs/RULES.md)
and [additional examples](docs/references/STYLEGUIDE_EXAMPLES.md).

## Configuration

Create a complete standalone configuration with `pysculpt init`. A minimal
`pysculpt.toml` can be:

```toml
exclude = ["migrations/**", "generated/"]

[lint]
select = ["PSC001", "PSC002"]
ignore = []
```

Use `[tool.pysculpt]` and `[tool.pysculpt.lint]` in pyproject.toml. Each explicitly
configured `module.order` or `class.order` must list every category for that scope
exactly once in nonempty groups. Omitted orders use built-in defaults.

Configuration discovery starts at the working directory and walks to the root,
using the nearest applicable file. Within a directory, pysculpt.toml wins over
pyproject.toml. Valid pyprojects without `tool.pysculpt` are skipped; malformed
candidates stop the check. One configuration applies to every input. An explicit
`--config FILE` bypasses discovery; files are never merged. Configuration files
are limited to 1 MiB.

```bash
pysculpt check . --config pysculpt.toml
pysculpt check . --select PSC001
pysculpt check . --ignore PSC002
```

CLI selection and ignoring each replace their corresponding configured list;
ignoring wins. Disabling both rules still checks file readability and syntax.
Exclusions add configuration-relative gitignore-style patterns to built-in and
ignore-file exclusions. Explicit `.py` files bypass recursive exclusions.
See [configuration, precedence and discovery details](docs/CONFIGURATION.md).

## Output

Text mode writes violations and counts to stdout, processing errors to stderr.
`--color auto|always|never` controls text colors. JSON mode emits one document on
stdout, including configuration and processing failures, with no text summary or
terminal colors. It contains `schema_version: 1`, `summary`, `violations` and
`errors`. [JSON contract and schema](docs/JSON_OUTPUT.md).

| Exit | Meaning |
|---|---|
| 0 | No enabled violations or processing errors, including empty discovery. |
| 1 | Enabled structural violations. |
| 2 | Argument, configuration or processing errors; takes priority over violations. |

## Scope and compatibility

The pinned Ruff parser targets Python 3.15 syntax, including PEP 695 aliases,
async declarations and pattern matching. Parsing is not Python bytecode
compilation, type checking or semantic validation. Only UTF-8 input is accepted,
with an optional BOM and LF, CRLF or CR line endings; unsupported encoding cookies
and invalid UTF-8 are errors. `.pyi` files are outside discovery.

Both the CLI and the library's `analyze` apply fixed limits before building the AST.

| Per-file resource | Inclusive maximum |
|---|---:|
| Source bytes | 8 MiB |
| Combined indentation and delimiter depth, including interpolated strings | 32 levels |
| Expression complexity, including physical line continuations | 256 cost units |
| Significant tokens across the whole file | 65,536 |

Wide, shallow lists, tuples, dictionaries, function signatures and calls are
supported within these limits, including neighboring lambda expressions,
comprehensions and interpolated strings. Each element and separator still consumes
the file's token budget. Comments, line breaks, indentation tokens and EOF are free.
Unusually complex expressions can exceed the fixed expression budget even when
their Python syntax is valid. The CLI reports a processing error for that path,
continues with later files while the run budget permits, and exits with code 2
even if it also found structural violations.

The CLI reuses one isolated parser process for up to 128 requests. Each exchange
has a five-second deadline and the worker has a 512 MiB memory budget (total
address space on Linux, additional address space on macOS, committed memory
on Windows). A timeout or worker failure causes the next file to use a fresh
worker. Discovery and checking share a 300-second deadline. Discovery allows
up to 32,768 retained entries and reports incomplete results if it runs out
of budget. The fixed entry budget caps paths and errors held before checking
and accommodates repositories with more than 20,000 Python files. Retained
diagnostics have a separate 32 MiB budget. The maximum
worker response is 256 MiB. Direct library calls run Ruff in the caller's
process and return `ProcessingError::Limit` for preflight limits. Callers that
need time and memory isolation must provide it themselves.

Only direct module/class declarations are ranked. Direct nested classes are
checked recursively; function and conditional bodies are opaque. Dynamic
factories and unresolved inheritance are not inferred from names.

macOS ARM64 is locally verified. Linux and Windows workflows are prepared;
remote runtime results remain pending. A generated artifact alone does not prove
platform compatibility.

## Contributing and license

See [contributing](CONTRIBUTING.md), [architecture](docs/ARCHITECTURE.md) and
[code of conduct](.github/CODE_OF_CONDUCT.md). Report vulnerabilities through
the [security policy](.github/SECURITY.md). Track future work in
[GitHub Issues](https://github.com/mrKazzila/pysculpt/issues) and GitHub Projects.
Licensed under the [MIT License](LICENSE).
