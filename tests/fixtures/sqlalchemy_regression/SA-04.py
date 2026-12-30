from sqlalchemy.orm import Mapped, declared_attr, mapped_column, relationship


class ModelMixin:
    @declared_attr.directive
    def __tablename__(cls) -> str:
        return cls.__name__.lower()

    @declared_attr.cascading
    def id(cls) -> Mapped[int]:
        return mapped_column(primary_key=True)

    @declared_attr
    @classmethod
    def owner(cls) -> Mapped["User"]:
        return relationship("User")
