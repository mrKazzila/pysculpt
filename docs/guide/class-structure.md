---
title: Organize methods in Python classes
description: Check Python class declaration order for fields, nested classes, constructors, properties, public methods, helpers, and factory methods.
---

# Organize methods in Python classes

[PSC001](../rule-reference/psc001.md) checks direct members of every traversed class.
The default layout places data declarations first, followed by nested classes,
initialization, other dunders, properties, public methods, helpers, and factories.

## A class with the default layout

<!-- pysculpt-example: exit=0 rules=none -->
```python
class Service:
    DEFAULT_TIMEOUT = 30

    class Settings:
        timeout = 30

    def __init__(self):
        self._ready = False

    def __repr__(self):
        return "Service()"

    @property
    def ready(self):
        return self._ready

    def run(self):
        self._prepare()

    def _prepare(self):
        self._ready = True

    @classmethod
    def create(cls):
        return cls()
```

## Supported class categories

| Default group | Category identifiers |
| --- | --- |
| 1 | `class-variables`, `constants`, `slots`, `enum-members` |
| 2 | `nested-classes` |
| 3 | `initializers`, `post-initializers` |
| 4 | `dunder-methods` |
| 5 | `properties` |
| 6 | `public-methods` |
| 7 | `protected-methods`, `private-methods` |
| 8 | `classmethods`, `staticmethods` |

Each row has equal priority. `__init__` and `__post_init__` have dedicated categories.
Other double-leading-and-trailing names are dunders. One leading underscore means
protected and two or more mean private, unless a known decorator establishes a
structural category. These are naming categories, not access control.

## Decorators, overloads, and Enums

Resolved `property`, `functools.cached_property`, `classmethod`, and `staticmethod`
take precedence over visibility. Recognized property getters, setters, and deleters
share the property category. Conflicting structural decorators stay unknown.
Async declarations use the same classification as sync declarations.

Consecutive same-name resolved overload signatures and an immediately following
implementation are grouped and ranked once using the implementation. A
signature-only group is ranked when its classifications agree.

Recognized standard-library Enums have a separate `enum-members` category. The
checker handles statically resolvable `auto()`, `_ignore_`, and member/nonmember
markers, and skips uncertain assignments. It does not sort member names or values.

## Nested classes

A direct class declaration inside another class is always a `nested-classes`
element, independently of its body kind. Its body gets a separate recursive check.
Diagnostics use a qualified class name such as `Service.Settings`. Classes inside
functions or conditional blocks are outside traversal.

See the [recognition policy](../RULES.md) for special cases and
[custom ordering](custom-ordering.md) to move factories or split equal groups.
