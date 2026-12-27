import typing

from typing import TypeAlias as Alias


Explicit: Alias = list[int]
Qualified: typing.TypeAlias = dict[str, int]

Implicit = tuple[int, ...]

type Modern = int | str
type Tree = int | list[Tree]
type Result[T] = T | None
