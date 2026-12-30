from pydantic.dataclasses import dataclass as validated_dataclass

from sqlalchemy.orm import (
    DeclarativeBase,
    Mapped,
    MappedAsDataclass,
    mapped_column,
)


class Base(
    MappedAsDataclass,
    DeclarativeBase,
    dataclass_callable=validated_dataclass,
):
    pass


class Customer(Base):
    __tablename__ = "customers"

    id: Mapped[int] = mapped_column(
        init=False,
        primary_key=True,
    )
    name: Mapped[str]

    def display(self) -> str:
        return self.name
