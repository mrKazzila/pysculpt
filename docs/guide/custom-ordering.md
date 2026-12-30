---
title: Define your own Python declaration order
description: Customize pysculpt module and class category groups, place factory methods earlier, and use equal priorities without changing the configuration format.
---

# Define your own Python declaration order

Module and class orders are independent. If you omit an order, that scope uses
the [built-in groups](../references/STYLEGUIDE.md#5-complete-built-in-canonical-order-configuration).
An explicit order replaces the whole list for that scope.

## Put class factories after constructors

In `pyproject.toml`, this complete class order moves factories before dunders and
ordinary methods:

```toml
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

The following is valid with that configuration, but produces `PSC001` under the
built-in order:

<!-- pysculpt-example: exit=1 rules=PSC001 -->
```python
class Service:
    def __init__(self):
        pass

    @classmethod
    def create(cls):
        return cls()

    def run(self):
        pass
```

For `pysculpt.toml`, change the table name to `[class]`. The same class order
applies to direct nested classes and recognized Enums.

## Equal-priority groups

The inner arrays define equal priorities. With `["classmethods", "staticmethods"]`
either kind can appear first. To enforce class methods before static methods,
replace that one group with these two groups in a **complete** order:

```toml
# Fragment of the order array, not a standalone configuration:
# ["classmethods"],
# ["staticmethods"],
```

Equal priority permits interleaving within the group. It does not require members
of one category to be adjacent. There is no alphabetical sorting within a category.

## Validation and precedence

Every category for the scope must appear **exactly once**, and no group may be
empty. Unknown categories, categories from the other scope, missing categories,
duplicates, and invalid types are configuration errors with exit code 2.

There are no partial patches or inherited order lists. Each invocation loads one
configuration file, discovered from its working directory or selected explicitly
with `--config`. CLI rule selection changes which diagnostics are enabled; it
does not change category order. See [configuration precedence](../CONFIGURATION.md#discovery-and-precedence).
