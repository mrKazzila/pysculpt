from typing import Self

from pydantic import BaseModel, field_validator, model_validator


class UserSchema(BaseModel):
    name: str
    age: int

    @field_validator("name")
    @classmethod
    def normalize_name(cls, value: str) -> str:
        return value.strip()

    @model_validator(mode="after")
    def check_model(self) -> Self:
        if self.age < 0:
            raise ValueError("Invalid age")
        return self

    @model_validator(mode="before")
    @classmethod
    def prepare_data(cls, data):
        return data
