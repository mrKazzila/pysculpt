import dataclasses as dc

from dataclasses import dataclass as dto
from typing import Generic, TypeVar


T = TypeVar("T")


@dto(frozen=True)
class Envelope(Generic[T]):
    payload: T

    @classmethod
    def wrap(cls, payload: T) -> "Envelope[T]":
        return cls(payload)


@dc.dataclass(kw_only=True)
class MetadataDTO:
    request_id: str


class PlainDTO:
    request_id: str
