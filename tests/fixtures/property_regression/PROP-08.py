class CustomDecorator:
    def setter(self, func):
        return func


class Service:
    @property
    def value(self):
        return 1

    value = CustomDecorator()

    @value.setter
    def value(self):
        return 2
