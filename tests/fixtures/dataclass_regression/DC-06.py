from dataclasses import KW_ONLY, dataclass


@dataclass
class Pagination:
    _: KW_ONLY

    LIMIT: int = 100
