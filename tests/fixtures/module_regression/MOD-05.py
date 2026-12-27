import logging

from typing import Final


TIMEOUT = 30

logger = logging.getLogger(__name__)
registry = {}
_cache = {}
counter = 0

MODULE_NAME = __name__


class Settings:
    timeout: int = TIMEOUT


settings = Settings()


def run() -> int:
    return settings.timeout


max_items: Final[int] = 100
