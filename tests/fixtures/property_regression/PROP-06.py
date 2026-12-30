import functools as ft


class Service:
    def run(self):
        pass

    @ft.cached_property
    def cached_value(self):
        return 42