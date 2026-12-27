from sqlalchemy.orm import Mapped, mapped_column, registry


mapper_registry = registry()


@mapper_registry.mapped
class Event:
    __tablename__ = "events"

    def run(self):
        pass

    id: Mapped[int] = mapped_column(primary_key=True)
