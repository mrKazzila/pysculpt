from sqlalchemy.orm import Mapped, mapped_column, registry


mapper_registry = registry()


@mapper_registry.mapped_as_dataclass
class Account:
    __tablename__ = "accounts"

    id: Mapped[int] = mapped_column(
        init=False,
        primary_key=True,
    )

    def display(self) -> str:
        return self.name

    name: Mapped[str]
