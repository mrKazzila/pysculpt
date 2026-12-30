---
title: Recognition policy and resource limits
description: Detailed syntax recognition policy for Python declarations, binding uncertainty, supported syntax, and pysculpt parser and CLI resource limits.
---

# Structural lint rules

[STYLEGUIDE.md](references/STYLEGUIDE.md) defines category identifiers, group membership and built-in order. [Examples](references/STYLEGUIDE_EXAMPLES.md) illustrate expected results. The following recognition policy describes the classifier.

| Rule | Scope | Example violation |
|---|---|---|
| PSC001 class-member-order | Direct members of each class, including Enum, schema, exception and nested classes | In Order, pay follows _validate. Report pay and cite _validate. |
| PSC002 module-member-order | Direct statements of each module | OrderService follows main. Report OrderService and cite main. |

Each rule compares a known category with the greatest preceding rank in its scope. Equal groups permit either order. Unknown statements preserve the running rank. The configured groups determine whether either example violates the rule. [Reporting contract](ARCHITECTURE.md#diagnostic-contract)

## Suppressing diagnostics

Place the directive on the line where the violation starts. For a multiline
function or class, use the opening declaration line.

```python
class Payment:
    def _record(self):
        pass

    def send(  # pysculpt: noqa: PSC001
        self, amount: int
    ):
        pass
```

A trailing `# pysculpt: noqa` suppresses every diagnostic on that physical line.
A comma-separated list after the colon limits suppression to the named rules.
A directive on a decorator, signature continuation, closing signature,
function body, or preceding-declaration witness has no effect on a diagnostic
anchored to a different line. A trailing directive on a class declaration
applies to that line and leaves the class body eligible for diagnostics.

Use an unindented standalone directive above the first statement to suppress
diagnostics throughout a file, including nested scopes:

```python
#!/usr/bin/env python3
# coding: utf-8
# pysculpt: noqa: PSC002

"""Module documentation."""
```

A standalone comment after the first statement or with indentation has no
suppression effect. pysculpt recognizes its own namespace in Python comment
tokens. Strings, docstrings, bare `# noqa`, `# ruff: noqa`, and
`# flake8: noqa` leave pysculpt diagnostics eligible for reporting.
Rule IDs are case-sensitive. Duplicate IDs have no additional effect.
Unknown codes made of ASCII letters and digits and starting with a letter
are ignored, while known codes in the same list still apply.
An empty list, missing comma, empty entry, or other malformed list invalidates
the directive.

Suppression leaves parsing, structural analysis and preceding-declaration
witnesses intact. Errors remain visible. Use
[per-file ignores](CONFIGURATION.md#diagnostic-suppression) to apply the same
rule suppression across a set of paths.

## Recognition policy

Resolve simple names and dotted references through earlier unconditional imports, including aliases. Track rebinding, deletion and shadowed builtins. Conditional writes and star imports make affected bindings uncertain until a later definite binding. Never execute imports or evaluate user code. A conditional block may invalidate bindings but contributes no child elements. Default argument expressions of functions and lambdas can rebind names in their defining scope. Function and lambda bodies are opaque. Resolution uses direct absolute imports and unshadowed builtins. Relative imports, assignment aliases, monkey-patching, dynamic namespace changes, and side effects across scopes are outside the resolver. Class type parameters shadow imports in bases and bodies, including directly nested classes. Class keywords do not establish a category.

* Classify ordinary imports as imports. Skip future imports, docstrings, comments, encoding cookies, shebangs and module __all__. Recognize the direct equality test between __name__ and the literal '__main__' in either operand order. Other conditional blocks, including TYPE_CHECKING, and arbitrary executable statements are unclassified.
* Recognize PEP 695 aliases and valued single-name assignments annotated with resolved typing.TypeAlias or typing_extensions.TypeAlias. An unmarked alias expression is ambiguous. For constants accept a single uppercase name (at least one uppercase character and no lowercase characters) with a supported literal, with or without an annotation. A resolved typing.Final or typing_extensions.Final annotation, bare or subscripted, accepts any single name with a value. The module exclusions for __all__ and functional Enum factories take precedence.
* Supported literals are numbers (including one unary plus or minus on a number), strings, bytes, booleans, None and ellipsis. Tuple, list, set and dictionary displays are supported recursively when every element, key and value qualifies. Parentheses and adjacent ordinary literal strings are accepted by the parser. Unpacking, binary operations, f-strings, template strings, comprehensions, attribute references and calls are outside the literal heuristic. No folding or evaluation is performed. Ordinary single-name class assignments and annotated fields are class variables, with __slots__ handled first. Skip destructuring, chained targets and arbitrary module runtime assignments. Functional Enum construction stays unclassified, including uppercase targets.
* At module level recognize direct builtin exception bases (including Exception and ValueError). The schema indicators are direct typing.TypedDict, typing_extensions.TypedDict, pydantic.BaseModel and pydantic.RootModel bases, including imported aliases and parameterized references. These syntactic indicators do not establish the semantic role of a class. A resolved dataclasses.dataclass decorator, bare or called, is transparent to this decision. Plain classes with no bases or only object are regular, including dataclasses. Leave unresolved inheritance, decorators or conflicting special indicators unclassified. A suffix such as Error or DTO supplies no evidence. Inside a class, every direct class declaration is a nested class regardless of its body kind.
* Recognize a resolved direct enum.Enum, IntEnum, StrEnum, Flag or IntFlag base, including qualified aliases and the builtin int, str, float and bytes mixins. Ambiguous bases or rebinding prevent inference. In a recognized Enum, first handle slots and special names. Single non-private member targets with literal values or resolved enum.auto() are members regardless of case. Annotation alone supplies no member value. Exclude sunder/dunder names, private names, descriptors and resolved nonmember wrappers. Honor preceding _ignore_ assignments to a string of comma- or whitespace-separated names or a list or tuple of literal strings. Conditional or dynamic writes make following membership uncertain. In-place mutation of an ignore list is outside the binding model. Leave uncertain Enum assignments unclassified, including arbitrary calls. For decorated functions in a recognized Enum, a resolved outermost enum.member makes an eligible name an Enum member. A resolved outermost enum.nonmember exposes the underlying function or descriptor. If a marker occurs beneath another decorator, an established outer descriptor supplies the category. Otherwise leave membership uncertain. The special-name and ignore-list exclusions apply before either marker. Ordinary Enum methods follow the regular method rules.
* For sync and async declarations use the same name classifier. Handle double-leading-and-trailing dunder names first (skip at module level). Otherwise two or more leading underscores mean private, one protected, and zero public. At class level recognize __init__ and __post_init__ individually before other dunders.
* Resolve property, functools.cached_property, classmethod and staticmethod. Recognize getter/setter/deleter attributes attached to a known property binding. Decorator categories override visibility. Explicit recognized decorator categories also take precedence over special method names. Ignore unrelated wrapper decorators when one structural decorator is clear. Conflicting structural decorators yield an unknown category.
* Group consecutive same-name resolved typing.overload or typing_extensions.overload signatures with the immediately following same-name implementation. Rank once using the implementation and anchor at the first signature. For a signature-only group rank once when all classifications agree. Mixed ambiguous groups stay unknown.

Only direct class statements trigger recursion. For PaymentService.Config.Retry, the placement of Retry is checked in PaymentService.Config and its methods in PaymentService.Config.Retry. Classes inside functions, conditionals, loops and exception handlers are outside traversal. Dynamic factories, cross-file inheritance, descriptor execution and implicit type aliases remain outside reliable static recognition.

## Offline rule help

Run `pysculpt rules`, `pysculpt explain PSC001` or `pysculpt explain PSC002`.
These commands do not inspect Python files or load project configuration.
Unknown rule IDs exit 2 and list supported IDs. Automatic fixes are not supported;
manual movement can alter Python execution and binding.

## Supported syntax and resource limits

The pinned Ruff parser targets Python 3.15 syntax, including PEP 695 aliases,
async declarations and pattern matching. Parsing is not Python bytecode
compilation, type checking or semantic validation. Only UTF-8 input is accepted,
with an optional BOM and LF, CRLF or CR line endings; unsupported encoding cookies
and invalid UTF-8 are errors. `.pyi` files are outside discovery.

Explicit lazy absolute imports from exactly `__future__` are rejected as syntax
errors, including inside nested bodies, matching CPython 3.15 AST construction.
Other compiler-only semantic restrictions remain outside this check.

Source syntax coverage is independent of the Python version used to install the
wheel. See the [compatibility verification guide](https://github.com/mrKazzila/pysculpt/blob/main/scripts/verification/README.md)
for the Python 3.9–3.15 installation matrix and focused Ruff syntax fixtures.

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
