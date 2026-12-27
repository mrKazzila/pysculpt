from typing import ClassVar

from sqlalchemy.orm import (
    DeclarativeBase,
    Mapped,
    MappedAsDataclass,
    mapped_column,
)


class Base(MappedAsDataclass, DeclarativeBase):
    pass


class Product(Base):
    __tablename__ = "products"

    VERSION: ClassVar[int] = 1

    id: Mapped[int] = mapped_column(
        init=False,
        primary_key=True,
    )
    name: Mapped[str]
    quantity: Mapped[int] = mapped_column(default=0)

    @property
    def available(self) -> bool:
        return self.quantity > 0
