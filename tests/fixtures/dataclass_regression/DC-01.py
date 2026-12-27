from dataclasses import dataclass, field
from typing import ClassVar


@dataclass(frozen=True, slots=True)
class UserDTO:
    VERSION: ClassVar[int] = 1

    id: int
    name: str
    roles: tuple[str, ...] = ()
    _metadata: dict[str, str] = field(
        default_factory=dict,
        init=False,
        repr=False,
        compare=False,
    )

    def display_name(self) -> str:
        return self.name
