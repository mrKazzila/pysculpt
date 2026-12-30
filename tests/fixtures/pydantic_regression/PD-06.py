from pydantic import BaseModel, Field


class ValidSchema(BaseModel):
    country: str
    label: str = Field(
        default_factory=lambda data: data["country"].upper()
    )


class InvalidOrderSchema(BaseModel):
    label: str = Field(
        default_factory=lambda data: data["country"].upper()
    )
    country: str
