from pydantic import BaseModel, Field


class IdentifierSchema(BaseModel):
    PREFIX: str = "item"

    identifier: str = Field(
        default_factory=lambda data: data["PREFIX"] + "-001"
    )
