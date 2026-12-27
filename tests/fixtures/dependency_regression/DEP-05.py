class Service:
    def _factory():
        return 42

    def run(self, value=_factory()):
        return value
