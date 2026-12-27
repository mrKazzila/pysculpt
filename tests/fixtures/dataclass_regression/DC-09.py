from dataclasses import field

from pydantic import Field, computed_field, field_validator
from pydantic.dataclasses import dataclass as validated_dataclass


@validated_dataclass
class ProductDTO:
    product_id: int
    name: str = Field(min_length=1)
    tags: list[str] = field(default_factory=list)

    def __post_init__(self) -> None:
        self.tags.append("created")

    @field_validator("name")
    @classmethod
    def normalize_name(cls, value: str) -> str:
        return value.strip()

    @computed_field
    @property
    def display_name(self) -> str:
        return self.name
