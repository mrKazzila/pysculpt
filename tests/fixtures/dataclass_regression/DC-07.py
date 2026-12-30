from dataclasses import dataclass, field


@dataclass
class BaseDTO:
    id: int
    label: str = "base"


@dataclass
class DerivedDTO(BaseDTO):
    label: str = "derived"
    extra: int = field(kw_only=True)


class UndecoratedDTO(BaseDTO):
    def display(self) -> str:
        return self.label

    active: bool = True
