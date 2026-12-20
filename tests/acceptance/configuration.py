"""Independent configuration acceptance against a rebuilt release binary.

Run: python3 -B tests/acceptance/configuration.py ./target/release/pysculpt [--show-output]
"""

import argparse
from pathlib import Path
import subprocess
import tempfile


SOURCE = """def run(): pass
class Service:
    def _helper(self): pass
    def work(self): pass
"""
MODULE = """[module]
order = [
    ["imports"],
    ["constants", "type-aliases", "exceptions"],
    ["enums"],
    ["schemas"],
    ["public-functions"],
    ["classes"],
    ["protected-functions", "private-functions"],
    ["main-guard"],
]
"""
CLASS = """[class]
order = [
    ["class-variables", "constants", "slots", "enum-members"],
    ["nested-classes"],
    ["initializers", "post-initializers"],
    ["dunder-methods"],
    ["properties"],
    ["protected-methods", "private-methods"],
    ["public-methods"],
    ["classmethods", "staticmethods"],
]
"""
PSC002 = (
    "case.py:2:1: PSC002 'Service' (classes) must precede "
    "'run' (public functions, line 1)"
)
PSC001 = (
    "case.py:4:5: PSC001 'work' (public methods) must precede "
    "'_helper' (protected methods, line 3) [Service]"
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--show-output", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)

    def verify(root, label, options, status, diagnostics=(), error=None, empty=False):
        before = {p: p.read_bytes() for p in root.parent.rglob("*") if p.is_file()}
        command = ["check", *options, "--color", "never"]
        run = subprocess.run(
            [binary, *command], cwd=root, text=True, capture_output=True, timeout=15
        )
        actual = tuple(line for line in run.stdout.splitlines() if ": PSC00" in line)
        assert run.returncode == status, (label, run)
        assert actual == diagnostics, (label, actual, diagnostics)
        if error is None:
            assert not run.stderr, (label, run.stderr)
            if status == 0:
                expected = (
                    "No Python files found.\n" if empty
                    else "Checked 1 Python file.\nAll checks passed!\n"
                )
                assert run.stdout == expected, (label, run.stdout)
        else:
            assert not run.stdout and error in run.stderr, (label, run)
        assert before == {p: p.read_bytes() for p in root.parent.rglob("*") if p.is_file()}
        print(f"PASS {label} (exit {status})")
        if args.show_output:
            print("  pysculpt " + " ".join(command))
            for stream, output in [("stdout", run.stdout), ("stderr", run.stderr)]:
                for line in output.splitlines():
                    print(f"  {stream}> {line}")

    with tempfile.TemporaryDirectory() as temp:
        outer = Path(temp)
        root = outer / "project"
        root.mkdir()
        (root / "case.py").write_text(SOURCE, encoding="utf-8")
        config = root / "pysculpt.toml"
        verify(root, "Built-in defaults", ["case.py"], 1, (PSC002, PSC001))

        config.write_text(CLASS, encoding="utf-8")
        verify(root, "Custom class order", ["case.py"], 1, (PSC002,))

        config.write_text(MODULE, encoding="utf-8")
        verify(root, "Custom module order", ["case.py"], 1, (PSC001,))

        tied = CLASS.replace(
            '["protected-methods", "private-methods"],\n    ["public-methods"]',
            '["protected-methods", "private-methods", "public-methods"]',
        )
        (outer / "pysculpt.toml").write_text(MODULE + tied, encoding="utf-8")
        config.unlink()
        (root / "pyproject.toml").write_text("[tool.other]\nflag = true\n", encoding="utf-8")
        verify(root, "Equal priority from ancestor", ["case.py"], 0)

        (root / "manual.toml").write_text("", encoding="utf-8")
        verify(
            root, "Explicit config takes precedence", ["case.py", "--config", "manual.toml"],
            1, (PSC002, PSC001),
        )

        config.write_text("", encoding="utf-8")
        verify(root, "CLI rule selection", ["case.py", "--select", "PSC001"], 1, (PSC001,))

        config.write_text("[lint]\nignore = ['PSC001']\n", encoding="utf-8")
        verify(root, "Configured rule ignore", ["case.py"], 1, (PSC002,))

        config.write_text("exclude = ['/case.py']\n", encoding="utf-8")
        verify(root, "Configured exclusion", ["."], 0, empty=True)
        verify(root, "Explicit file bypasses exclusion", ["case.py"], 1, (PSC002, PSC001))

        config.write_text("[class]\norder = [['constants']]\n", encoding="utf-8")
        verify(root, "Invalid selected config", ["."], 2, error="class.order: missing category")
        verify(
            root, "Missing explicit config", [".", "--config", "missing.toml"], 2,
            error="Configuration reading error",
        )

    print("11 PASS / 0 FAIL")


if __name__ == "__main__":
    main()
