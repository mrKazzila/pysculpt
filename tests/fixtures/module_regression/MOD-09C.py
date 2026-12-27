lazy import mod_lazy_probe_dependency as dependency
lazy from mod_lazy_probe_secondary import VALUE as secondary

lazy import mod_lazy_audit_missing_dependency

import sys


loaded_before = (
    "mod_lazy_probe_dependency" in sys.modules,
    "mod_lazy_probe_secondary" in sys.modules,
)


def resolve_first() -> int:
    return dependency.VALUE


def resolve_second() -> int:
    return secondary


def resolve_missing():
    return mod_lazy_audit_missing_dependency
