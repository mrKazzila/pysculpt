---
title: Declaration categories and default order
description: Normative module and class declaration categories, built-in priority groups, visibility conventions, nested classes, and complete default TOML orders.
---

# pysculpt — Python Structural Style Guide

This document defines only the ordering requirements for declarations in Python modules and classes. It is based on sections 8 and 9 of the original Python Style Guide. Other requirements concerning code style, architecture, and quality are outside the scope of pysculpt.

## 1. Python module (.py) ordering

The built-in canonical order, from the top of the file to the bottom:

1. Imports.
2. Constants, type declarations, and exception classes.
3. Enumerations (Enum).
4. DTOs and schemas.
5. Regular classes.
6. Public functions, including asynchronous functions.
7. Protected and private functions (`_x`, `__x`), including asynchronous functions.
8. `if __name__ == '__main__':`.

Principle: declarations intended for external use and imports appear first; implementation details appear last.

## 2. Class member ordering

The built-in canonical order:

1. Class variables, constants, `__slots__`, and Enum members (for enumerations only).
2. Nested classes.
3. `__init__` and `__post_init__`.
4. Other dunder methods (`__repr__`, `__str__`, `__eq__`, etc.).
5. Properties.
6. Public methods.
7. Protected and private methods (`_x`, `__x`).
8. Class methods and static methods.

## 3. Visibility categories and Enum

### 3.1 Functions and methods

| Name pattern | Module-level function | Class method |
|---|---|---|
| `process` | `public-functions` | `public-methods` |
| `_validate` | `protected-functions` | `protected-methods` |
| `__reset` | `private-functions` | `private-methods` |
| `__repr__` | Do not classify as private | `dunder-methods` |

The terms protected and private refer to naming conventions rather than Python access restrictions. At module level, `__name` is not subject to class name mangling; both leading-underscore forms typically indicate a non-public API. For pysculpt, they are separate configurable categories. Names of the form `__name__` are not considered private; special module-level functions are not checked as regular functions in the MVP.

In the built-in canonical order, public declarations precede protected and private declarations; the latter two categories have equal priority. Users may define a strict order between them. `__init__` and `__post_init__` are placed before other dunder methods. Class methods, static methods, and properties take precedence over visibility-based classification. Separate combinations of visibility and decorator type are not introduced in the MVP.

### 3.2 Enum

At module level, enumerations form a separate `enums` category, placed after constants, types, and exceptions and before schemas. Recognize known base classes from the standard-library `enum` module: `Enum`, `IntEnum`, `StrEnum`, `Flag`, and `IntFlag`, including direct imports, qualified names, and resolvable import aliases. Do not infer that a class is an Enum from its name alone or claim full resolution of arbitrary inheritance. The functional API `Enum(...)` and ambiguous inheritance are not classified as Enum in the MVP.

Within a recognized Enum, ordinary enumeration member declarations belong to the separate `enum-members` category. They are not regular constants, even when their names are written in UPPER_CASE. By default, this category has the same priority as class variables, constants, and slots. Enum methods follow the regular class canonical order. Special names (`_ignore_`, `_order_`, dunder names), descriptors, `enum.nonmember`, and ambiguous declarations must not automatically be treated as enumeration members. Account for statically resolvable exceptions; when uncertain, skip classification rather than guessing. Do not check alphabetical member order, values, `auto()` sequences, or naming style. A future formatter must preserve the relative order of Enum members.

### 3.3 Nested classes

- A direct `class` declaration in another class body belongs to the `nested-classes` category, regardless of its name, decorators, or class type (regular class, Enum, DTO, exception, etc.).
- Built-in priority: after class variables, constants, slots, and Enum members, but before initializers and post-initializers. Users may override the position of this category through the class configuration.
- Check the body of each nested class independently using the class canonical order, recursively at any nesting depth. If a nested class is recognized as an Enum, classify its members as `enum-members`.
- Members of a nested class do not participate in the ordering check of the enclosing class or module. Compare priorities only between direct declarations within the same scope.
- Violations involving the position of a nested class or the ordering within its body belong to PSC001. Diagnostics must identify the exact location of the offending declaration and the qualified name of the class being checked (e.g., `PaymentService.Config`).
- In the MVP, recursive class traversal covers direct `class` declarations in module and class bodies. Classes declared inside functions or conditional blocks are excluded from this traversal. The relative order of multiple nested classes within the same priority group is not restricted.
- Automatic relocation of nested classes is outside the MVP. Future formatting must account for dependencies and class body execution.

## 4. pysculpt-specific clarifications (additional requirements)

- The built-in canonical order applies without configuration. Users may override module and class category ordering independently.
- Categories within the same group have equal priority. By default, the relative order of elements with equal priority is unrestricted. This preserves the combined groups from the original guide. Users may split groups and define a stricter order.
- Docstrings, shebangs, encoding declarations, and `from __future__` imports follow Python-specific rules rather than arbitrary user-defined ordering.
- Asynchronous declarations are classified in the same way as synchronous declarations. `classmethod` and `staticmethod` take precedence over visibility-based classification. Getters, setters, and deleters belong to properties; related overload declarations must not generate false positives.
- DTOs, exceptions, and type declarations are classified using explicitly defined syntactic indicators. Ambiguous declarations must not be classified based on names alone; document the limitations of classification heuristics.
- Unclassified elements are not assigned fabricated categories and do not constitute violations by themselves. Check the order of known direct declarations within a single scope; do not mix the contents of conditional blocks and functions with their enclosing scope.
- In the current MVP, the tool only reads and checks source code. Reordering declarations, autofix, and formatting are reserved for future versions.

## 5. Complete built-in canonical order configuration

```toml
[tool.pysculpt.module]
order = [
    ["imports"],
    ["constants", "type-aliases", "exceptions"],
    ["enums"],
    ["schemas"],
    ["classes"],
    ["public-functions"],
    ["protected-functions", "private-functions"],
    ["main-guard"],
]

[tool.pysculpt.class]
order = [
    ["class-variables", "constants", "slots", "enum-members"],
    ["nested-classes"],
    ["initializers", "post-initializers"],
    ["dunder-methods"],
    ["properties"],
    ["public-methods"],
    ["protected-methods", "private-methods"],
    ["classmethods", "staticmethods"],
]
```

Each category for the relevant scope must appear exactly once in a user-defined order. `enum-members` applies only to recognized Enum classes. The new set of categories replaces the former general `functions` category in the draft specification.

Out of scope: sorting imports within a group, whitespace formatting, type checking, naming conventions, architectural dependencies, logging, testing style, SQL, and other checks provided by Ruff, ty, or Semgrep.
