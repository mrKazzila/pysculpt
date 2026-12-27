from pydantic import BaseModel, field_serializer, model_serializer


class EventSchema(BaseModel):
    name: str

    @field_serializer("name")
    def _serialize_name(self, value: str) -> str:
        return value.upper()

    @model_serializer(mode="wrap")
    def serialize_model(self, handler):
        return handler(self)
