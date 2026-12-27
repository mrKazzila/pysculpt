from typing import Literal, overload


class Parser:
    @overload
    @classmethod
    def parse(cls, value: str) -> int: ...

    @overload
    @classmethod
    def parse(cls, value: bytes) -> int: ...

    @classmethod
    def parse(cls, value: str | bytes) -> int:
        return int(value)

    def run(self) -> int:
        return self.parse("10")


@overload
def encode(raw: Literal[True]) -> bytes: ...


@overload
def encode(raw: bool) -> str | bytes: ...


def encode(raw: bool) -> str | bytes:
    return b"x" if raw else "x"
