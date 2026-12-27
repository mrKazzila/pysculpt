from typing import Annotated, ClassVar

from pydantic import BaseModel, ConfigDict, Field, PrivateAttr


class UserSchema(BaseModel):
    VERSION: ClassVar[int] = 1

    model_config = ConfigDict(frozen=True)

    id: int
    name: str = Field(min_length=1)
    age: Annotated[int, Field(ge=0)]
    tags: list[str] = Field(default_factory=list)

    _token: str = PrivateAttr(default="")
    _cache: dict[str, str] = PrivateAttr(default_factory=dict)

    def display_name(self) -> str:
        return self.name
