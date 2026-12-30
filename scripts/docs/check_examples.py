#!/usr/bin/env python3
"""Check documentation snippets with the real CLI; never execute Python examples."""

import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib

import yaml


ROOT = Path(__file__).resolve().parents[2]
FENCE = re.compile(r"^```([\w-]+)[^\n]*\n(.*?)^```\s*$", re.M | re.S)
EXAMPLE = re.compile(
    r"<!-- pysculpt-example: exit=(\d) rules=([A-Za-z0-9,]+) -->\s*"
    r"```python\n(.*?)^```",
    re.M | re.S,
)


def run(binary, cwd, *args, expected=0):
    result = subprocess.run(
        [str(binary), *args], cwd=cwd, capture_output=True, text=True, timeout=30
    )
    if result.returncode != expected:
        raise ValueError(
            f"{args}: expected exit {expected}, got {result.returncode}\n"
            f"{result.stdout}\n{result.stderr}"
        )
    return result.stdout


def check(binary):
    examples = configs = data_blocks = 0
    with tempfile.TemporaryDirectory(prefix="pysculpt-docs-") as temporary:
        cwd = Path(temporary)
        clean = cwd / "clean.py"
        clean.write_text("class Service:\n    def run(self): pass\n")
        default = cwd / "pysculpt.toml"
        default.write_text(run(binary, cwd, "init", "--stdout"))
        defaults = tomllib.loads(default.read_text())
        namespaced = tomllib.loads(run(binary, cwd, "init", "--pyproject", "--stdout"))
        if namespaced["tool"]["pysculpt"] != defaults:
            raise ValueError("Standalone and namespaced defaults disagree")

        for path in sorted((ROOT / "docs").rglob("*.md")):
            if "explanations" in path.parts:
                continue
            text = path.read_text()
            for match in EXAMPLE.finditer(text):
                exit_code, rules, source = match.groups()
                fixture = cwd / "example.py"
                fixture.write_text(source)
                output = run(
                    binary, cwd, "check", str(fixture), "--config", str(default),
                    "--no-cache", "--output-format", "json", expected=int(exit_code),
                )
                report = json.loads(output)
                actual = sorted({item["rule_id"] for item in report["violations"]})
                expected_rules = [] if rules == "none" else sorted(rules.split(","))
                if actual != expected_rules or report["errors"]:
                    raise ValueError(f"{path}: expected {expected_rules}, got {report}")
                if fixture.read_text() != source:
                    raise ValueError(f"{path}: source changed during check")
                examples += 1
            for language, content in FENCE.findall(text):
                if language == "toml":
                    document = tomllib.loads(content)
                    settings = document.get("tool", {}).get("pysculpt", document)
                    if set(settings) & {"class", "module", "lint", "exclude"}:
                        config = cwd / "snippet.toml"
                        if "tool" in document:
                            config = cwd / "pyproject.toml"
                        config.write_text(content)
                        run(binary, cwd, "check", str(clean), "--no-cache", "--config", str(config))
                        configs += 1
                    # The normative order must match the binary, not a copied list.
                    if path.name == "STYLEGUIDE.md":
                        for scope in ("module", "class"):
                            if settings[scope] != defaults[scope]:
                                raise ValueError(f"{path}: default {scope} order drifted")
                    data_blocks += 1
                elif language == "yaml":
                    yaml.safe_load(content)
                    data_blocks += 1
                elif language == "json":
                    json.loads(content)
                    data_blocks += 1

        # Check the tutorial's diagnostic and silent-success claims directly.
        service = cwd / "service.py"
        service.write_text("class Service:\n    def _validate(self): pass\n    def run(self): pass\n")
        diagnostic = run(binary, cwd, "check", "service.py", "--color", "never", "--no-cache", expected=1)
        expected = "service.py:3:5: PSC001 'run' (public methods) must precede '_validate' (protected methods, line 2) [Service]"
        tutorial = (ROOT / "docs/getting-started/quick-start.md").read_text()
        if expected not in diagnostic or expected not in tutorial:
            raise ValueError("Quick-start diagnostic no longer matches the CLI")
        if run(binary, cwd, "check", str(clean), "--quiet", "--no-cache"):
            raise ValueError("Clean quiet checks should be silent")

        # Ensure the complete command and flag inventory stays documented.
        reference = (ROOT / "docs/reference/cli.md").read_text()
        help_text = run(binary, cwd, "--help")
        commands = re.findall(r"^  ([a-z][a-z-]+)\s{2,}", help_text, re.M)
        if not commands:
            raise ValueError("No commands found in CLI help")
        for command in [None, *commands]:
            if command and command not in reference:
                raise ValueError(f"Undocumented CLI command: {command}")
            help_text = run(binary, cwd, *([command] if command else []), "--help")
            for option in set(re.findall(r"--[a-z][a-z-]*", help_text)):
                if option not in reference:
                    raise ValueError(f"Undocumented CLI option: {command} {option}")

        # Prove the custom-order tutorial changes the intended example's result.
        custom = (ROOT / "docs/guide/custom-ordering.md").read_text()
        config_text = next(content for language, content in FENCE.findall(custom) if language == "toml")
        config = cwd / "pyproject.toml"
        config.write_text(config_text)
        fixture = cwd / "factory.py"
        fixture.write_text(next(EXAMPLE.finditer(custom)).group(3))
        run(binary, cwd, "check", str(fixture), "--config", str(config), "--no-cache")

        # Exercise documented safe initialization modes in a disposable project.
        project = cwd / "project"
        project.mkdir()
        run(binary, project, "init")
        if tomllib.loads((project / "pysculpt.toml").read_text()) != defaults:
            raise ValueError("init differs from documented defaults")
        (project / "pysculpt.toml").unlink()
        (project / "pyproject.toml").write_text('[project]\nname = "example"\n')
        run(binary, project, "init", "--pyproject")
        run(binary, project, "check", str(clean), "--no-cache")
        # Invalid configuration is a processing error even with rule output disabled.
        invalid = cwd / "invalid.toml"
        invalid.write_text('[class]\norder = [["public-methods"]]\n')
        run(binary, cwd, "check", str(clean), "--config", str(invalid), "--no-cache", expected=2)

    print(f"Verified {examples} Python examples, {configs} TOML configurations, {data_blocks} data blocks, CLI help, initialization, and custom ordering")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    args = parser.parse_args()
    try:
        check(args.binary.resolve(strict=True))
    except (ValueError, KeyError, yaml.YAMLError, subprocess.SubprocessError) as error:
        parser.exit(1, f"Documentation example check failed: {error}\n")
