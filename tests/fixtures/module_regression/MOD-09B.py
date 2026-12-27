import sys

from typing import Final


__lazy_modules__: Final[tuple[str, ...]] = (
    "mod_lazy_probe_dependency",
)

import mod_lazy_probe_dependency as dependency


loaded_before = (
    "mod_lazy_probe_dependency" in sys.modules
)


def resolve() -> int:
    return dependency.VALUE
