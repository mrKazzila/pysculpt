"""Module with optional imports."""

from __future__ import annotations

import sys


if sys.version_info >= (3, 10):
    from collections.abc import Iterable
else:
    from typing import Iterable


try:
    import tomllib
except ImportError:
    tomllib = None


def run() -> int:
    return 1


import math
