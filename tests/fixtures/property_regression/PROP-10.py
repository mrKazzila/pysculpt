class Base:
    @property
    def value(self):
        return self._value


class Child(Base):
    @Base.value.setter
    def value(self, new_value):
        self._value = new_value