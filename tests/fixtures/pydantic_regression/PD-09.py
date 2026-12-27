from pydantic import BaseModel, field_validator


class ScoreSchema(BaseModel):
    score: int

    @field_validator("score", mode="after")
    @classmethod
    def increment(cls, value: int) -> int:
        return value + 1

    @field_validator("score", mode="after")
    def multiply(cls, value: int) -> int:
        return value * 2
