from functools import cached_property

from pydantic import BaseModel, computed_field


class ProductSchema(BaseModel):
    price: int
    quantity: int

    @computed_field
    @property
    def total(self) -> int:
        return self.price * self.quantity

    @computed_field
    @cached_property
    def discounted_total(self) -> int:
        return self.total - 1

    @computed_field
    def description(self) -> str:
        return f"Total: {self.total}"
