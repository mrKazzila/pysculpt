class CustomDecorator:
    def setter(self, func):
        return func


foreign = CustomDecorator()


class Service:
    @foreign.setter
    def action(self):
        pass