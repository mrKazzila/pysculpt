from sqlalchemy.ext.hybrid import hybrid_property
from sqlalchemy.orm import DeclarativeBase, Mapped, mapped_column


class Base(DeclarativeBase):
    pass


class Product(Base):
    __tablename__ = "products"

    id: Mapped[int] = mapped_column(primary_key=True)
    price: Mapped[int]
    quantity: Mapped[int]

    @hybrid_property
    def total(self) -> int:
        return self.price * self.quantity

    @total.inplace.setter
    def _total_setter(self, value: int) -> None:
        self.price = value // self.quantity

    @total.inplace.expression
    @classmethod
    def _total_expression(cls):
        return cls.price * cls.quantity

    def recalculate(self) -> int:
        return self.total
