class Outer:
    if enabled:
        class Conditional:
            def run(self):
                pass

            value = 1

    class Visible:
        def run(self):
            pass

        value = 2

    def execute(self):
        class Local:
            def run(self):
                pass

            value = 3
