def feature(value):
    match value:
        case {'key': [first, *rest]} if first:
            return rest
        case int() | str():
            return value
