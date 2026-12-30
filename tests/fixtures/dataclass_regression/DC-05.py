from dataclasses import dataclass


@dataclass
class RequestDTO:
    name: str

    LIMIT: int = 100
