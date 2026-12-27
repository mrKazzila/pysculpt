from dataclasses import InitVar, dataclass, field


@dataclass
class Difference:
    left: InitVar[int]
    right: InitVar[int]

    result: int = field(init=False)

    def __post_init__(self, left: int, right: int) -> None:
        self.result = left - right
