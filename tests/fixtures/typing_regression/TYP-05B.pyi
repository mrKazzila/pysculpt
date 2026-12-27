from typing import overload


class Parser:
    @overload
    @classmethod
    def parse(cls, value: str) -> int: ...

    @overload
    @classmethod
    def parse(cls, value: bytes) -> int: ...

    def run(self) -> int: ...


@overload
def parse(value: str) -> int: ...


@overload
def parse(value: bytes) -> int: ...
