from typing import ClassVar, Final, final
from typing_extensions import Final as ExtFinal
from typing_extensions import TypeAlias as ExtAlias
from typing_extensions import override


LegacyAlias: ExtAlias = list[int]

max_requests: ExtFinal[int] = int("100")


class Parent:
    @property
    def name(self) -> str:
        return "parent"


@final
class Child(Parent):
    limit: Final[ClassVar[int]] = int("10")
    budget: ClassVar[Final[int]] = int("20")
    plain: Final[int] = int("30")

    @property
    @override
    def name(self) -> str:
        return "child"

    @classmethod
    @final
    def build(cls) -> "Child":
        return cls()

    def run(self) -> str:
        return self.name
