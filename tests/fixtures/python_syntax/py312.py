type Pair[T] = tuple[T, T]

def feature[T](value: T):
    return f"{value["key"]}"
