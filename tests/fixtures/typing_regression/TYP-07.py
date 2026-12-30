from __future__ import annotations

from typing import Final
from typing import TYPE_CHECKING as CHECK


if CHECK:
    from datetime import datetime as DateTime


def serialize(value: DateTime) -> str:
    return value.isoformat()


if CHECK:
    from decimal import Decimal

    class Hidden:
        def run(self) -> None:
            pass

        value: int


LIMIT: Final[int] = 10
