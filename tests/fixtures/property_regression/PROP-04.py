from functools import cached_property as cached
import functools as ft


class Service:
    @cached
    def cached_alias(self):
        return 1

    @ft.cached_property
    def cached_qualified(self):
        return 2

    @property
    def value(self):
        return self._value

    @value.getter
    def value(self):
        return self._value

    @value.setter
    def value(self, new_value):
        self._value = new_value

    @value.deleter
    def value(self):
        del self._value

    def run(self):
        pass