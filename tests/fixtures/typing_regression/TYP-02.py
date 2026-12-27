from typing import Callable, TypeVar, TypeVarTuple
from typing import ParamSpec as Parameters


T = TypeVar("T")
P = Parameters("P")
Ts = TypeVarTuple("Ts")
DefaultT = TypeVar("DefaultT", default=int)


class User:
    pass


BoundT = TypeVar("BoundT", bound=User)


def invoke(
    func: Callable[P, T],
    *args: P.args,
    **kwargs: P.kwargs,
) -> T:
    return func(*args, **kwargs)


def pack(*args: *Ts) -> tuple[*Ts]:
    return args
