from sqlalchemy.ext.hybrid import hybrid_method
from sqlalchemy.orm import (
    DeclarativeBase,
    Mapped,
    mapped_column,
    reconstructor,
    validates,
)


class Base(DeclarativeBase):
    pass


class User(Base):
    __tablename__ = "users"

    id: Mapped[int] = mapped_column(primary_key=True)
    name: Mapped[str]

    @validates("name")
    def _validate_name(self, key: str, value: str) -> str:
        return value.strip()

    @reconstructor
    def _on_load(self) -> None:
        pass

    @hybrid_method
    def matches(self, value: str) -> bool:
        return self.name == value
