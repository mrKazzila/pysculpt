type Pair[T, U = int] = tuple[T, U]

type Variadic[*Ts] = tuple[*Ts]


class Container[T: (int, str), U = int]:
    type Value = T

    def get(self) -> T:
        return self.value

    value: T


def identity[T](value: T) -> T:
    return value
