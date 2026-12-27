from types import SimpleNamespace


__all__ = ["client"]


def _build_client() -> SimpleNamespace:
    return SimpleNamespace(name="example")


def __getattr__(name: str):
    if name == "client":
        return _build_client()

    raise AttributeError(name)


def __dir__() -> list[str]:
    return sorted(set(globals()) | set(__all__))


def ping() -> str:
    return "pong"
