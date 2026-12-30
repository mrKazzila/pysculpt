---
title: Python declaration order rules
description: Reference for PSC001 class-member-order and PSC002 module-member-order, the two structural lint rules implemented by pysculpt.
---

# Python declaration order rules

| Rule | Name | Checked scope |
| --- | --- | --- |
| [PSC001](psc001.md) | `class-member-order` | Direct class members, including directly nested classes and recognized Enums. |
| [PSC002](psc002.md) | `module-member-order` | Direct module declarations. |

Both rules are enabled by default. They report declarations whose category should
precede an earlier declaration according to the effective order. Equal-priority
groups allow either order. Unclassified statements do not reset the running rank.

Use `pysculpt rules` to list rules offline and `pysculpt explain PSC001` or
`pysculpt explain PSC002` for offline help. Rule IDs are case-sensitive.

[Rule selection](../CONFIGURATION.md#discovery-and-precedence) can be configured
or overridden using `--select` and `--ignore`. Processing errors are separate
from rules and remain visible even when both rules are disabled.

Automatic correction is not supported. See [recognition and limits](../RULES.md)
for the complete classification policy.
