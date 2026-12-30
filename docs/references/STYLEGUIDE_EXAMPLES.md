---
title: Python declaration ordering examples
description: Python module, class, Enum, overload, visibility, and custom-order examples illustrating the pysculpt structural style guide.
---

# pysculpt — Structural Style Guide Examples

These examples illustrate the ordering requirements in [the style guide](STYLEGUIDE.md).
Documentation CI checks the marked Python examples against the built-in defaults.
Custom-order notes explain when configuration changes the result. See the
[recognition policy](../RULES.md) for the limits of static classification.

## 1. Python module

### Valid order

<!-- pysculpt-example: exit=0 rules=none -->
```python
"""Order processing."""

from enum import StrEnum
from typing import TypedDict

DEFAULT_CURRENCY = 'USD'
type OrderId = str


class OrderError(Exception):
    pass


class OrderStatus(StrEnum):
    NEW = 'new'
    PAID = 'paid'


class OrderDTO(TypedDict):
    id: OrderId
    status: OrderStatus


class OrderService:
    pass


def main() -> None:
    _validate()


def _validate() -> None:
    __reset()


def __reset() -> None:
    pass


if __name__ == '__main__':
    main()
```

### Invalid order

<!-- pysculpt-example: exit=1 rules=PSC002 -->
```python
def main() -> None:
    pass


class OrderService:
    pass
```

Expected diagnostic: a regular class must be declared before a function under the built-in canonical order.

## 2. Python class

### Valid order

<!-- pysculpt-example: exit=0 rules=none -->
```python
class Order:
    """An order."""

    DEFAULT_CURRENCY = 'USD'
    __slots__ = ('_total',)

    def __init__(self, total: int) -> None:
        self._total = total

    def __repr__(self) -> str:
        return f'Order(total={self._total})'

    @property
    def total(self) -> int:
        return self._total

    @total.setter
    def total(self, value: int) -> None:
        self._total = value

    async def pay(self) -> None:
        self._validate()

    def _validate(self) -> None:
        pass

    def __reset(self) -> None:
        self._total = 0

    @classmethod
    def from_total(cls, total: int) -> 'Order':
        return cls(total)

    @staticmethod
    def default_total() -> int:
        return 0
```

### Invalid order

<!-- pysculpt-example: exit=1 rules=PSC001 -->
```python
class Order:
    def _validate(self) -> None:
        pass

    async def pay(self) -> None:
        self._validate()
```

Expected diagnostic: public method `pay` must appear before protected method `_validate`.

## 3. Elements with equal priority

<!-- pysculpt-example: exit=0 rules=none -->
```python
class Factory:
    @staticmethod
    def default_value() -> int:
        return 0

    @classmethod
    def create(cls) -> 'Factory':
        return cls()
```

Under the built-in canonical order, both methods have equal priority. There is no violation. If a user explicitly places class methods before static methods, the same example must produce a diagnostic.

## 4. Custom canonical order

For example, a user may prefer to place factory class methods immediately after the constructor, before regular methods.

<!-- pysculpt-example: exit=1 rules=PSC001 -->
```python
class Order:
    def __init__(self, total: int) -> None:
        self.total = total

    @classmethod
    def create(cls) -> 'Order':
        return cls(0)

    def pay(self) -> None:
        pass
```

This is a violation under the built-in canonical order. With the corresponding custom configuration, the order is valid.

## 5. Ambiguous elements

<!-- pysculpt-example: exit=0 rules=none -->
```python
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from external import SomeType


def helper() -> None:
    pass


registry = build_registry()
```

An import inside a conditional block is not considered a regular top-level module import. An arbitrary runtime assignment must not automatically be classified as a constant simply because it appears at module level. Such elements must not produce ordering diagnostics by themselves.

## 6. Public, protected, and private module-level functions

### Valid order

<!-- pysculpt-example: exit=0 rules=none -->
```python
async def process() -> None:
    pass


def __reset() -> None:
    pass


def _validate() -> None:
    pass
```

Protected and private functions have equal priority, so their relative order does not matter. Double leading underscores at module level are a naming convention, not name mangling.

### Invalid order

<!-- pysculpt-example: exit=1 rules=PSC002 -->
```python
def _validate() -> None:
    pass


async def process() -> None:
    pass
```

Expected PSC002 diagnostic: public function `process` must appear before protected function `_validate`.

## 7. Enum

### Valid module and Enum body order

<!-- pysculpt-example: exit=0 rules=none -->
```python
from enum import StrEnum as StringEnum
from enum import auto


class Status(StringEnum):
    PENDING = auto()
    ACTIVE = auto()
    archived = auto()

    def is_active(self) -> bool:
        return self is Status.ACTIVE

    @classmethod
    def default(cls) -> 'Status':
        return cls.PENDING


class Order:
    pass
```

`Status` belongs to `enums`; `PENDING`, `ACTIVE`, and `archived` belong to `enum-members`. Their names and relative order are not checked. The import alias `StringEnum` must be recognized.

### Invalid module order

<!-- pysculpt-example: exit=1 rules=PSC002 -->
```python
from enum import Enum


class Order:
    pass


class Status(Enum):
    NEW = 'new'
```

Expected PSC002 diagnostic: Enum `Status` must appear before regular class `Order`.

### Invalid Enum body order

<!-- pysculpt-example: exit=1 rules=PSC001 -->
```python
from enum import Enum


class Status(Enum):
    def is_active(self) -> bool:
        return self is Status.ACTIVE

    ACTIVE = 'active'
```

Expected PSC001 diagnostic: Enum member `ACTIVE` must appear before public method `is_active`.

## 8. Decorator precedence and dunder methods

<!-- pysculpt-example: exit=0 rules=none -->
```python
class Service:
    def __init__(self) -> None:
        pass

    def __repr__(self) -> str:
        return 'Service()'

    @property
    def _value(self) -> int:
        return 0

    def process(self) -> None:
        pass

    def _validate(self) -> None:
        pass

    def __reset(self) -> None:
        pass

    @classmethod
    def _create(cls) -> 'Service':
        return cls()

    @staticmethod
    def __helper() -> int:
        return 0
```

Valid order: `_value` belongs to properties, `_create` to class methods, and `__helper` to static methods. `__repr__` is a dunder method, while `__reset` is a private method.


## 9. Nested classes

### Valid placement and independent checks

<!-- pysculpt-example: exit=0 rules=none -->
```python
from enum import StrEnum


class PaymentService:
    DEFAULT_CURRENCY = 'USD'

    class Status(StrEnum):
        PENDING = 'pending'
        COMPLETED = 'completed'

        def is_completed(self) -> bool:
            return self is self.COMPLETED

    class Config:
        timeout: int = 30

        class Retry:
            attempts: int = 3

    def __init__(self) -> None:
        self.status = self.Status.PENDING

    def process(self) -> None:
        pass
```

`Status` and `Config` belong to `nested-classes` in `PaymentService`. `Retry` belongs to `nested-classes` in `PaymentService.Config`. Each class body is checked independently; `PENDING` and `COMPLETED` belong to `enum-members` in `PaymentService.Status`. There are no violations.

### Invalid nested class placement

<!-- pysculpt-example: exit=1 rules=PSC001 -->
```python
class PaymentService:
    def process(self) -> None:
        pass

    class Config:
        timeout: int = 30
```

Expected PSC001 diagnostic in scope `PaymentService`: nested class `Config` must appear before public method `process`. The body of `Config` itself is valid.

### Invalid order inside a nested class

<!-- pysculpt-example: exit=1 rules=PSC001 -->
```python
class PaymentService:
    class Config:
        def _validate(self) -> None:
            pass

        def validate(self) -> None:
            self._validate()

    def process(self) -> None:
        pass
```

Expected PSC001 diagnostic only in scope `PaymentService.Config`: public method `validate` must appear before protected method `_validate`. The placement of `Config` in `PaymentService` is valid.

### Custom canonical order

```toml
[tool.pysculpt.class]
order = [
    ["class-variables", "constants", "slots", "enum-members"],
    ["initializers", "post-initializers"],
    ["dunder-methods"],
    ["properties"],
    ["public-methods"],
    ["protected-methods", "private-methods"],
    ["classmethods", "staticmethods"],
    ["nested-classes"],
]
```

With this complete custom canonical order, the example with `Config` after `process` is valid. The same canonical order also applies within all nested classes.
