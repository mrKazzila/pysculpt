from dataclasses import dataclass


@dataclass(frozen=True, order=True)
class SortKey:
    priority: int
    sequence: int
