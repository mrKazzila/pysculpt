import pydantic
from pydantic import BaseModel as Model
from pydantic import RootModel


class AliasSchema(Model):
    id: int


class QualifiedSchema(pydantic.BaseModel):
    name: str


class Items(RootModel[list[int]]):
    pass


class DerivedSchema(AliasSchema):
    def display(self) -> str:
        return str(self.id)

    active: bool = True
