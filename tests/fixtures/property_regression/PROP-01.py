class Foo:
    __ACLASSATTR = 0

    def __init__(n: int):
        self.__n = n

    @property
    def n(self):
        """The n getter."""
        return self.__n

    @n.setter
    def n(self, new_n: int):
        """The n setter befor @classmethod creates a warning."""
        self.__n = new_n

    @classmethod
    def a_classattr(cls):
        return cls.__ACLASSATTR
