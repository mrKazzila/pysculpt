---
title: Structural linting for Python
description: Learn how pysculpt enforces Python declaration order, how scopes and category priorities work, and where static recognition stops.
---

# Structural linting for Python

Structural linting checks the placement of declarations. A consistent order gives
each module and class a familiar layout: imports and shared declarations near the
top, public interfaces before implementation helpers, and entry-point guards last.

pysculpt parses source, assigns categories to declarations it can recognize, and
checks their order. It reads source without importing or executing it. It does
not inspect application behavior, resolve project-wide types, or sort names
alphabetically.

## Categories and priorities

Each category belongs to a configured priority group. Earlier groups should
appear before later groups. Declarations within one group can appear in either
order; for example, protected and private methods have equal priority by default.

Each known declaration is compared with the first preceding declaration at the
greatest rank seen in that scope. A diagnostic points at the declaration that
should have appeared earlier and cites that preceding witness. Unknown statements
do not reset the running rank.

## Scopes stay separate

[PSC002](../rule-reference/psc002.md) checks direct module statements.
[PSC001](../rule-reference/psc001.md) checks direct class members, recursively including
direct nested classes. Methods in a nested class do not participate in the
enclosing class's order.

Function bodies and conditional blocks are opaque to traversal. A class inside
a function, `if`, loop, or exception handler is outside the checked class tree.
This keeps conditional contents from being confused with unconditional declarations.

## Recognition has deliberate limits

Recognition uses syntax and earlier known imports, including aliases. Ambiguous
inheritance, dynamic factories, runtime assignments, and uncertain bindings may
remain unclassified. A name ending in `Error` or `DTO` does not establish a role.
Unknown declarations are not violations by themselves.

See [recognition and resource limits](../RULES.md) for the full policy, including
decorators, Enums, overloads, supported literals, and parser limits.

## Adopt alongside existing checks

Run pysculpt with your [Ruff](../integrations/ruff.md) checks and test suite. Begin
with the defaults, then agree on a [custom order](custom-ordering.md) if needed.
Add [pre-commit](../integrations/pre-commit.md) or
[CI](../integrations/github-actions.md) once the expected layout is established.

There is no automatic correction. Moving definitions can affect class body
execution, decorators, default values, and name binding. Review changes manually.
