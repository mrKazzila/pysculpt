---
title: JSON output contract
description: Version 1 pysculpt JSON report fields, diagnostic coordinates, schema compatibility, deterministic ordering, errors, and exit status.
---

# JSON output contract, schema version 1

Use `pysculpt check . --output-format json`. Text remains the default.
The [machine-readable schema](json-schema-v1.json) describes the version 1 shape.
A completed check emits one UTF-8 JSON object and a trailing newline on stdout.
Colors are ignored, including --color always. Text summaries and diagnostic
stderr output are not mixed into JSON. No timestamps or durations are included.
Persistent cache hits use the same schema, diagnostic ordering, and exit status
as uncached checks. Use `--no-cache` to disable cache reads and writes.

## Fields

The top-level fields are integer `schema_version` (exactly 1), object `summary`,
array `violations` and array `errors`. Empty arrays are always `[]`.

Summary contains nonnegative integer `discovered_files`, `checked_files`,
`failed_files`, `violation_count`, `error_count`. Discovered files are the unique
Python candidates accepted by discovery. Checked files include files with lint
violations and successfully analyzed files whose violations are all
[suppressed](CONFIGURATION.md#diagnostic-suppression). Suppressed violations
contribute neither records nor counts. Failed files equal discovered minus
checked. Missing inputs and other
discovery errors contribute to error_count but not failed_files. Configuration
failures occur before discovery, so all file counters are zero. Array lengths
match violation_count and error_count.

Each violation contains:

- `rule_id`: PSC001 or PSC002; `rule_name`: class-member-order or module-member-order.
- `path`: relative to the working directory when beneath it, otherwise absolute.
  Native separators and absolute path prefixes are retained. Unicode is preserved;
  non-Unicode OS paths use replacement characters and cannot be round-tripped.
- `scope`: dotted class name, or null for a module (identified by path).
- `message`: human-readable description of the pair; not a stable machine identifier.
- `element` and `preceding`: offending declaration and first preceding declaration
  at the greatest rank. Each contains `name` (string or null), `category` (stable
  style-guide key, such as public-methods), `range` (start/end), `line` and `column`.
  Unnamed declarations have null names even if the message uses a source excerpt.

Each error contains `kind`, `path`, `message`, `range`, `line`, `column`. Kinds are
`discovery`, `read`, `encoding`, `parse`, `file`, `configuration`, `execution`.
Path is null only when unavailable. Syntax errors carry a range and position;
other current error kinds use null for all three position fields. Lexical resource
limit errors include their threshold and source position in the message. Configuration
messages identify settings when available, and path identifies the configuration
file. Errors are separate from lint rules; a parse failure suppresses violations
for that file only.

## Positions and ordering

Ranges are **zero-based UTF-8 byte offsets, half-open [start, end)** into the
original source, including all three bytes of an optional UTF-8 BOM. They are
diagnostic spans, not entire AST statements; decorators are excluded from a
function/class diagnostic header. Both conflicting declarations retain their own
range. Syntax errors can have zero-width ranges.

Lines and columns are **one-based**. Columns count Unicode scalar values, not
UTF-8 bytes, grapheme clusters or terminal cells. A tab counts as one scalar.
A leading BOM is excluded from displayed columns. LF, CRLF and standalone CR each
count as one line break; byte ranges retain original line endings.

Violations are sorted by path, diagnostic start byte, then rule ID. Errors are
sorted by path, kind, then message; current kind ordering is discovery, read,
encoding, parse, file. Repeated identical checks in the same environment have
identical output. OS-specific error wording and path spelling can differ across
platforms. JSON object key order is not part of the compatibility contract.

## Compatibility and failures

Consumers must check schema_version and tolerate additive object fields.
Removing/renaming fields, changing their types, range units, or counter meanings
requires a new schema version. Category identifiers and rule identities are
stable in version 1. Messages, whitespace and object key ordering may change.
Optional values are explicit null, never omitted.

Exit codes are unchanged: 0 clean/empty, 1 violations, 2 processing/configuration
errors (priority over violations). Successfully parsed check arguments select the
requested reporter, including configuration failures. Clap argument failures
(unknown flags, invalid rule IDs, missing option values), help and version occur
before dispatch and retain ordinary CLI text behavior. JSON is not promised for
them even if --output-format json occurs in argv.
`--quiet` and `--output-format json` are mutually exclusive. Passing both reports
a usage error on stderr, produces no JSON document, and exits 2.

Crashes, termination, broken stdout pipes and OS failures outside normal control
can prevent a complete document. JSON does not imply safe automatic reordering.

## Clean result

```json
{
  "schema_version": 1,
  "summary": {
    "discovered_files": 1,
    "checked_files": 1,
    "failed_files": 0,
    "violation_count": 0,
    "error_count": 0
  },
  "violations": [],
  "errors": []
}
```
