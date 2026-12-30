lazy import typing as t
lazy from typing import Final as Marker


first: Marker[int] = int("10")
second: t.Final[int] = int("20")

lazy = "ordinary identifier"


def run() -> int:
    return first + second


lazy import math as math_module
