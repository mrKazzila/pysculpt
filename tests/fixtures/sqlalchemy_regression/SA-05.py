from sqlalchemy.ext.hybrid import hybrid_property as hp
from sqlalchemy.orm import DeclarativeBase, Mapped, mapped_column


class Base(DeclarativeBase):
    pass


class Product(Base):
    __tablename__ = "products"

    id: Mapped[int] = mapped_column(primary_key=True)
    price: Mapped[int]
    quantity: Mapped[int]

    @hp
    def total(self) -> int:
        return self.price * self.quantity

    @total.setter
    def total(self, value: int) -> None:
        self.price = value // self.quantity

    @total.expression
    def total(cls):
        return cls.price * cls.quantity
