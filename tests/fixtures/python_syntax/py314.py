def feature(value):
    try:
        return t"result: {value!r}"
    except ValueError, TypeError:
        return None
