type Values[T = int, *Ts = *tuple[str, ...], **P = [int]] = tuple[T, *Ts]

def feature[T = int](value: T):
    return value
