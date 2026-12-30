from pydantic import BaseModel, ValidationInfo, field_validator


class ValidRange(BaseModel):
    start: int
    end: int

    @field_validator("end")
    @classmethod
    def check_end(cls, value: int, info: ValidationInfo) -> int:
        if value < info.data["start"]:
            raise ValueError("Invalid range")
        return value


class InvalidOrderRange(BaseModel):
    end: int
    start: int

    @field_validator("end")
    @classmethod
    def check_end(cls, value: int, info: ValidationInfo) -> int:
        if value < info.data["start"]:
            raise ValueError("Invalid range")
        return value
