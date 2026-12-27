class LogMessage:
    @property
    def package(self) -> str:
        return ""

    @package.setter
    def package(self, value: str) -> None:
        self.bar = value

    @property
    def message(self) -> str:
        return ""

    @message.setter
    def message(self, value: str) -> None:
        self.foo = value