---
title: Organize Python module declarations
description: Enforce a consistent Python module structure using imports, constants, types, exceptions, Enums, schemas, classes, functions, and main guards.
---

# Organize Python module declarations

With the built-in order, a module places imports first, shared declarations next,
then classes and functions, and finally its `__main__` guard. [PSC002](../rule-reference/psc002.md)
reports conflicts between known direct module declarations.

## A module with the default layout

<!-- pysculpt-example: exit=0 rules=none -->
```python
from enum import Enum
from typing import TypedDict

TIMEOUT = 30
type JobId = str

class JobError(Exception):
    pass

class State(Enum):
    READY = "ready"

class JobData(TypedDict):
    id: JobId

class Worker:
    pass

def run():
    _prepare()

def _prepare():
    pass

if __name__ == "__main__":
    run()
```

`type JobId = str` is Python 3.12+ syntax. The checker parses it independently of
the interpreter used to install pysculpt; it does not run the file.

## Supported module categories

| Default group | Category identifiers |
| --- | --- |
| 1 | `imports` |
| 2 | `constants`, `type-aliases`, `exceptions` |
| 3 | `enums` |
| 4 | `schemas` |
| 5 | `classes` |
| 6 | `public-functions` |
| 7 | `protected-functions`, `private-functions` |
| 8 | `main-guard` |

Categories in the same row have equal priority. An explicit order must include
every module category once. The [normative default order](../references/STYLEGUIDE.md)
and [custom ordering guide](custom-ordering.md) provide the complete TOML.

## Special cases

- Docstrings, comments, future imports, and module `__all__` are skipped.
- Constants use supported literal assignments or a resolved `typing.Final`
  annotation. Arbitrary computed assignments are not inferred to be constants.
- Type aliases need PEP 695 syntax or a valued, single-name assignment annotated
  with resolved `typing.TypeAlias` or `typing_extensions.TypeAlias`.
- Exception, Enum, and schema roles require known syntactic indicators.
  Unknown bases or decorators can prevent classification. Dataclasses with no
  bases or only `object` are regular classes when their decorators resolve.
- Functions share the same visibility categories whether sync or async.
  Module dunder functions are skipped.
- Only a direct equality test between `__name__` and `"__main__"` establishes
  a main guard. Other conditional bodies, including `TYPE_CHECKING`, are not ranked.

The [recognition policy](../RULES.md#recognition-policy) details supported bases,
bindings, literals, and uncertainty. This layout does not sort imports within
their category or check naming conventions.
