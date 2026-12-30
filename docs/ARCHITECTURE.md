---
title: pysculpt architecture
description: Contributor reference for the Rust analysis library, parser, classification, order validation, diagnostics, CLI isolation, and resource safeguards.
---

# Architecture

The Rust 2024 package contains the analysis library and the read-only CLI binary. They share the parser, classifiers and order validator through the public library API.

## Parser and dependencies

The parser adapter uses Astral's published `ruff_python_parser`, `ruff_python_ast` and `ruff_text_size`, all pinned to `=0.0.23`. Cargo.lock records the dependency graph. The adapter and CLI also use the existing locked ruff_source_file crate at the same pin for physical line boundaries. The parser crates require Rust 1.98. The locked library was built with Rust 1.98.0 and the quality gates were run on stable Rust 1.100.1. Upgrade the pinned Ruff crates together and exercise the fixture suite. [Published parser crate](https://docs.rs/ruff_python_parser/0.0.23/ruff_python_parser/)

The adapter parses a complete module with the pin's latest stable target (Python 3.15). Grammar and target-version errors stop classification. This is a syntactic check, without Python bytecode compilation, import execution or type checking. Integration tests exercise PEP 695 aliases and generic functions, async declarations and structural pattern matching.

Before classification, a Ruff statement-only AST walk rejects explicit lazy
absolute imports from exactly `__future__`, including in nested bodies. The
pinned raw parser accepts this combination, while CPython 3.15 rejects it during
AST construction. The syntax error covers the full import statement in original
UTF-8 bytes. Other compiler-only semantic restrictions remain outside this check.

Serde and TOML handle binary configuration. TOML uses parsing and deserialization features. The Cargo lockfile keeps the existing Ruff and traversal dependencies pinned.

After the 8 MiB source-size check and decoding, a streaming Ruff lexer enforces three inclusive limits before parsing. Combined indentation and open delimiter depth may reach 32. Expression cost may reach 256 across physical continuations. For ordinary comma-separated elements inside delimiters, the lexer carries the outer prefix and the most expensive sibling. This permits wide, shallow literals, calls and signatures. Each delimiter frame tracks pending lambda headers so their parameter separators contribute to expression cost. A comprehension keeps its clause cost within its containing frame, while interpolated strings have their own frames. Nested frames carry the surrounding expression's prefix. Uncertain delimiter sequences and unfinished groups retain the conservative logical-line check.

The file-wide budget is 65,536 significant tokens. Every element, operator and delimiter counts, including commas and closing delimiters. EOF, comments, logical and nonlogical newlines, indentation and dedentation are exempt. The next significant token returns `ProcessingError::Limit`. These fixed limits can reject valid Python. Token count bounds lexical work units, while actual memory use also depends on the source and the platform.

Direct callers of `analyze` run Ruff in their own process. The CLI adds worker isolation with a 512 MiB OS memory budget, a 256 MiB response limit and the exchange deadline described below. Discovery and analysis share a 300-second deadline, with a 32,768-entry discovery budget and a 32 MiB accounting budget for retained diagnostics. A per-file limit produces a file processing error naming the threshold and, for lexical limits, the line and column in the message. The CLI preserves available diagnostics and returns exit code 2, including for partial reports.

## From a file to a violation

The analysis entry point is `analyze(module_name, bytes)`. It returns either a module scope or a processing error. `validate(&scope, &order)` returns borrowed PSC001 and PSC002 conflicts with both elements and their owning scope. A caller can validate the same model against multiple orders.

1. Discovery yields unique paths and processing errors. Read original UTF-8 bytes including original line endings. Ruff consumes the original text, including an optional UTF-8 BOM. UTF-8 encoding cookies accept utf-8, utf_8 and utf8, case-insensitively, in a first-line comment or a second-line comment after a blank or comment line. Report unsupported declared encodings, invalid UTF-8 and files exceeding the size or lexical complexity limits documented in the [rules guide](RULES.md#supported-syntax-and-resource-limits) as file errors.
2. Parse once. For each direct module statement emit an element in source order. Each direct class owns a separate ordered vector for its body. Repeat for direct nested classes, including classes whose outer classification is unknown. A class header is classified in the enclosing execution context. Class-body lookup starts with module bindings and its own earlier bindings. Ordinary enclosing class locals are unavailable inside a nested class body.
3. Represent each scope by its module or dotted class name and declaration span. Within a file, scope and source position identify an element even when names repeat. Use separate Rust enums `ModuleCategory` and `ClassCategory`, one variant per key in the corresponding style-guide table (e.g. `TypeAliases`, `EnumMembers`). Store `Element<C>` with optional category, optional name, full statement span including decorators, and diagnostic span beginning at the declaration keyword or assignment target. Keep overload constituent spans. For functions and classes the diagnostic ends at the end of the name. A single-name assignment points to its target, a type statement to its keyword through its name and a guard to its keyword through its condition. Imports use their statement span. An overload group retains the diagnostic of its first signature. Comments outside AST ranges have no assigned owner.
4. Compile groups once to separate category-to-rank tables. Both scopes call the same typed validation function. Its sole running state is the first element at the greatest rank seen. For an unknown category continue. For a lower rank emit one violation pointing to that witness. For a greater rank replace the witness. Equal ranks preserve it. Thus ranks 1, 4, unknown, 2, 3 yield two violations against 4. Each scope takes linear time and constant auxiliary validator space.
5. The checker returns structured records. Reporters handle rendering and the CLI chooses the exit code. The structural model imports neither clap nor TOML. The CLI resolves rule selection and filters conflicts before record construction.

## Configuration and discovery

The CLI resolves one configuration from the invocation working directory, with `--config` taking precedence. Discovery walks toward the filesystem root and prefers `pysculpt.toml` over `pyproject.toml` within each directory. It skips valid unrelated pyprojects and stops on malformed or unreadable candidates. Files are loaded independently, with the first applicable file supplying all settings. See the [configuration contract](CONFIGURATION.md#discovery-and-precedence).

The binary's configuration module parses TOML, extracts `tool.pysculpt` when appropriate, and deserializes a strict raw schema with serde. The validated configuration holds typed orders, deduplicated rule sets and compiled exclusion matchers. Omitted scopes use the library defaults. Explicit groups resolve to category enums by their existing keys and use `Order::from_groups` to check completeness and compile ranks. The CLI overrides the selected and ignored sets independently, then subtracts the ignored IDs to produce the effective rules. The library remains independent of CLI arguments, TOML and file discovery.

Discovery uses the existing `ignore` crate for both its walker and gitignore-style configuration matchers. The selected file's containing directory anchors patterns. Outside that tree only unanchored basename patterns apply. Configuration patterns are additive and prune matching directories before traversal. Explicit Python files bypass discovery filters. The fixed entry budget bounds retained normalized Python candidates and discovery errors before physical identity deduplication. Explicit inputs also count pending distinct directory roots during the input collection phase. Ignored paths, ordinary visited directories, and non-Python files do not consume candidate slots. The 32,768-entry limit has headroom over the measured 21,189-file Home Assistant checkout while keeping collections bounded and avoiding a new configuration option. A report names the discovery limit, diagnostic budget or deadline if traversal stops early. See the [file discovery contract](CONFIGURATION.md#files-and-discovery).

## CLI orchestration

The binary entry point initializes clap, runs discovery and analysis, reports the
result and maps it to an exit status. Discovery sorts normalized path candidates
before physical deduplication (device and inode on Unix, volume and file index on
Windows). The sequential runner opens each discovered source without following
a symlink at the file name. Linux and macOS also reject symlinks in parent path
components. Before reading, the runner verifies that the open handle refers to a
regular file with the same identity recorded in discovery. Explicit file
symlinks are resolved during discovery, so this check applies to their targets.

The runner sends the original bytes and module name to a reusable parser worker.
The request reader caps the module-name field at 128 KiB and source bytes at 8 MiB.
The worker installs its memory limit before reading requests and serializes each
scope with suppression metadata, or a processing error, as a JSON object. The
existing streaming lexer pass identifies namespaced comment tokens and tracks
whether the first statement has started. The worker collects enabled header
suppressions and the physical line starts of trailing directives. The parent enforces a five-second
deadline across request writes and response decoding. It kills and reaps a worker
after a timeout, IPC failure or 128 processed requests. A subsequent file gets a
new worker. At most one parser process is active per invocation.

The runner passes each complete scope to validate with the resolved
`CanonicalOrder`. With all rules disabled it still analyzes each file and skips
order validation. Otherwise it filters the borrowed conflicts using global rule
selection, compiled per-file ignores, and source directives matched to the
primary diagnostic line. It converts remaining conflicts to owned declaration
records, preserving both spans, categories, locations and the dotted class scope
where applicable. Suppression leaves the scope model and witness selection intact. A line-start index maps
byte offsets into the original source. Diagnostics and typed processing failures
remain separate from rendering.

The text reporter writes diagnostics and counts to stdout and errors to stderr. Diagnostic text uses a bounded 8 KiB buffer, explicitly flushed after every file, including on interactive terminals. Terminal detection and automatic color selection use the underlying stdout. Summary output and stderr remain separate. Any write or explicit flush failure, including a broken pipe, stops checking and returns exit 2 with an execution error on stderr when available. A closed stdout descriptor follows the runtime's descriptor handling; on platforms that reopen it to the null device, output is discarded with the normal check status. There is no guarantee of a complete diagnostic or summary after an output failure. Public JSON output is unchanged. It shows short source lines and underlines single-line spans when printable ASCII and space indentation make alignment unambiguous. Syntax or encoding failures skip that file. Missing inputs and discovery failures contribute to the error count independently of the failed-file count.

The binary can reuse complete per-file results from a bounded on-disk cache.
Lookup follows the verified source open and bounded read. The key hashes the
original bytes with the discovered path, effective ranks, selected rules,
effective per-file ignores, record format and executable digest. The source bytes
cover both inline and file-level directives. The cache stores rule and category keys, declaration
names and byte spans. The runner rebuilds locations and excerpts, and applies the
same reporting budget and ordering in both paths. Publication uses a single
staging file and atomic replacement under a writer lock. Each key probes up to
four adjacent violation slots, preserving the fixed storage bound while reducing collision
evictions. Publication combines the header and payload into one buffered write.
Successful results with no enabled violations use a separate checksummed index
of at most 8,192 complete cache keys. It is read once and updated at cache drop,
merging the latest on-disk keys while holding the existing writer lock. Its
format has a separate magic value and bounded read. The index stores no source
or diagnostic records. See the
[cache contract](CONFIGURATION.md#persistent-cache) for paths and limits.

## Diagnostic contract

Default text violations use a header in the form `path:line:column: RULE message [scope]`. The message names both categories and both declarations where named. Module scope uses the file path. Quiet text groups violations by file and scope and omits excerpts and summaries. Both text modes report processing errors on stderr.

JSON check output is one stdout object with integer schema_version (initially 1), violations and errors arrays, including on configuration failure. Each violation has rule_id, rule_name, path, scope (dotted class name or null for module), message, element and preceding. Each element contains name (nullable), category (style-guide key), range ({start,end} byte offsets), line and column. Use the diagnostic span for both records. Errors carry kind (discovery, read, encoding, parse, file, configuration or execution), path, message and nullable range, line and column. A parse error suppresses violations for that file only. Counts follow directly from the arrays.

Offsets are zero-based UTF-8 bytes with exclusive ends in the original file. Lines and columns start at one. Count Unicode scalar values, including tabs as one character, and each LF, CRLF or standalone CR as one line break. Build a line-start index once per file. Exit 2 if errors exist, otherwise 1 if violations exist, otherwise 0. Source bytes are only opened for reading.

## Output and auxiliary commands

`json_reporter` adapts the existing CLI Run and Diagnostic records using serde
and serde_json. The worker protocol also serializes library scopes and processing
errors.
CLI declarations retain the optional original name alongside their display label,
so unnamed syntax serializes as null without changing text output. JSON counters
use the same Run values and exit-code calculation. Configuration failures use
the same JSON envelope before discovery. See [the JSON contract](JSON_OUTPUT.md).

Static Rule metadata drives clap values, configuration ID validation, runner
rule IDs, JSON names, rules listing and embedded explain documentation. There
are exactly two entries; no dynamic registry or plugins are introduced.
Explain examples are checked by library and release-CLI tests.

`init` enumerates typed category ALL slices, groups them by existing default
Order priorities using a BTreeMap, and emits deterministic standalone TOML.
It never duplicates the default rank table. create_new(true) atomically refuses
existing files, directories and symlinks, including broken links. Write or sync
failures return exit 2 and may leave an incomplete new file; retry never overwrites
it. --stdout performs no file writes. An informational existing-config notice
does not parse or merge that candidate.

CI and archive preparation remain outside the binary and library.

## pyproject.toml initialization

`init --pyproject` explicitly selects namespaced defaults; --stdout bypasses all
filesystem work in either format. Generation reuses the same typed order and
rule metadata as standalone output. The append operation preserves the original
text and validates the complete candidate through `config::validate_pyproject`,
which delegates to the same parser and RawConfig validation used by `check`.
No alternate schema or format-preserving TOML editor is introduced.

The updater rejects local standalone conflicts, symlinks/non-regular targets,
existing namespaces and incompatible TOML structures. It holds a File::try_lock
lock, retains an open same-file identity handle, and compares bytes and metadata
before replacement. A NamedTempFile in the same directory holds the fully written,
synchronized candidate. Unix uses atomic persist/rename with preserved mode bits
and matching owner/group, refusing extended/inherited ACLs. Windows uses
ReplaceFileW with ACL-preserving flags=0. Temporary objects clean up on ordinary
error paths. Remaining noncooperating-writer and crash limits are documented in
[configuration initialization](CONFIGURATION.md#initialization).

Previously locked dependencies are reused: tempfile moves from dev-only to
runtime, same-file is available on every platform, windows-sys 0.61 supplies the
Windows replacement API, and libc supplies Linux ACL detection. No package
versions or Ruff pins change. These details remain entirely in the CLI layer.
