import platform


__version__ = platform.python_version()
__build__ = f"python-{__version__}"


def version_info() -> str:
    return __build__
