from .models import User


class Repository:
    def get(self) -> User:
        return User("example")
