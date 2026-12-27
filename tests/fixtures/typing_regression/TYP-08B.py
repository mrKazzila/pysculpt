from dataclasses import dataclass
from typing import dataclass_transform as transform


@transform()
def record[T](cls: type[T]) -> type[T]:
    return dataclass(cls)


@record
class Record:
    value: int

    def get(self) -> int:
        return self.value
