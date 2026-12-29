"""Render LLVM source coverage totals as a Markdown table."""
import json
from pathlib import Path
import sys


def render_health(health):
    fields = {
        "Profiles discovered": "profiles_discovered",
        "Profiles successfully merged": "profiles_merged",
        "Expected excluded profiles": "expected_excluded_profiles",
        "Unexpected invalid profiles": "unexpected_invalid_profiles",
    }
    rows = [f"Measurement status **{health['measurement_status']}**", ""]
    rows.extend(f"- {label}: {health[key]:,}" for label, key in fields.items())
    if counts := health.get("parser_worker_execution"):
        rows += [f"- Parser worker entry point executions: {counts['worker_run']:,}",
                 f"- Parser worker stdin field reads: {counts['stdin_read_field']:,}"]
    if error := health.get("error"):
        rows += ["", error]
    return "\n".join(rows)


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
    if health := report.get("profile_health"):
        rows += ["", render_health(health)]
    return "\n".join(rows)


if __name__ == "__main__":
    print(render(json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))))
