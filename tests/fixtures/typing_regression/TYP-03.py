from typing import NewType as Nominal
from typing import TypeAliasType as AliasFactory


UserId = Nominal("UserId", int)

Identifier = AliasFactory("Identifier", int | str)


class User:
    pass


UserKey = Nominal("UserKey", User)

Users = AliasFactory("Users", list[User])
