"""Render LLVM source coverage totals as a Markdown table."""
import json
from pathlib import Path
import sys


def render(report):
    dataset, = report["data"]
    totals = dataset["totals"]
    rows = ["## Rust source coverage", "",
            "| Metric | Covered | Uncovered | Total | Coverage |",
            "| --- | ---: | ---: | ---: | ---: |"]
    for key in ("lines", "regions", "functions", "instantiations", "branches"):
        metric = totals.get(key)
        if not metric or not metric["count"]:
            rows.append(f"| {key.title()} | — | — | — | Unavailable |")
            continue
        count, covered = metric["count"], metric["covered"]
        rows.append(f"| {key.title()} | {covered:,} | {count - covered:,} | "
                    f"{count:,} | {covered / count:.2%} |")
    return "\n".join(rows)


if __name__ == "__main__":
    print(render(json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))))
