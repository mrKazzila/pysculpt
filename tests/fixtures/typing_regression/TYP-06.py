from typing import (
    NotRequired,
    Protocol,
    ReadOnly,
    Required,
    TypedDict,
    runtime_checkable,
)


@runtime_checkable
class Reader(Protocol):
    def read(self) -> bytes: ...

    @property
    def closed(self) -> bool: ...


class Payload(TypedDict, total=False):
    id: Required[int]
    name: NotRequired[str]
    revision: ReadOnly[int]


FunctionalPayload = TypedDict(
    "FunctionalPayload",
    {"user-id": int},
    total=False,
)
