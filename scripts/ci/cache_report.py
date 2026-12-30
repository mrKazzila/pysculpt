"""Presentation-only benchmark cache reports; action success is not a save receipt."""
import argparse
import html
import json
import math
import os
from pathlib import Path
import time


def lookup(step):
    if step.get("outcome") != "success":
        return "Unavailable"
    outputs = step.get("outputs", {})
    if outputs.get("cache-hit") == "true":
        return "HIT"
    if outputs.get("cache-matched-key"):
        return "HIT (fallback)"
    # v5 leaves cache-hit unset on a normal miss. The primary key confirms
    # lookup was attempted; unavailable caching can return false with no key.
    return "MISS" if outputs.get("cache-primary-key") else "Unavailable"


def saved(step):
    # actions/cache/save has no output confirming creation. A successful step can
    # also mean an immutable key already exists or a reserve/upload warning.
    return {"success": "Completed (unconfirmed)", "failure": "FAILED",
            "cancelled": "Cancelled", "skipped": "Skipped"}.get(
                step.get("outcome"), "Unavailable")


def number(value):
    if type(value) not in (int, float) or not math.isfinite(value) or value < 0:
        return None
    return value


def measurement(value, unit):
    if number(value) is None:
        return "Unavailable"
    if unit == "bytes":
        return f"{value / (1024 * 1024):.2f} MiB ({value:,} bytes)"
    return f"{value:.2f} s"


def cell(value):
    return html.escape(str(value)).replace("|", "&#124;").replace("`", "&#96;").replace("\r", " ").replace("\n", " ")


def render(report):
    lines = ["# pysculpt benchmark cache preparation", "",
             f"Repository: {cell(report['repository'])}", "",
             f"Preparation duration: {measurement(report['seconds'], 'seconds')}", "",
             "| Project / cache | Pinned revision | Cache lookup | Validation | Preparation | Cache save | Snapshot size | Preparation time |",
             "|---|---|---|---|---|---|---:|---:|"]
    for row in report["caches"]:
        lines.append("| " + " | ".join([
            cell(row["name"]), cell(row["revision"][:12]),
            cell(row["lookup"]), cell(row["validation"]), cell(row["preparation"]),
            cell(row["save"]), measurement(row["bytes"], "bytes"),
            measurement(row["seconds"], "seconds")]) + " |")
    lines += ["", "<details>", "<summary>Cache identity details</summary>", "",
              "| Cache | Repository | Full pinned revision | Matched cache key |",
              "|---|---|---|---|"]
    for row in report["caches"]:
        lines.append("| " + " | ".join(cell(row[key]) for key in (
            "name", "repository", "revision", "matched_key")) + " |")
    lines += ["", "</details>", "",
              "HIT/MISS describe cache lookup; INVALID describes rejected restored data. "
              "CREATED means prepared locally, not confirmed uploaded.",
              "Cache save completion is unconfirmed: actions/cache/save provides no creation receipt. "
              "Unavailable measurements remain null in JSON; they are never zero.",
              "Corpus time covers validation/fetch/packing; total preparation time includes cache actions. "
              "BASE/Cargo per-cache timing and Cargo size are not measured."]
    return "\n".join(lines) + "\n"


def read_json(path):
    try:
        value = json.loads(path.read_text())
        return value if isinstance(value, dict) else {}
    except (OSError, ValueError):
        return {}


def make_report(kind, repository, revision, name, steps, observations, directory, seconds):
    def row(label, restore, save):
        step = steps.get(restore, {})
        return {"name": label, "repository": repository, "revision": revision,
                "lookup": lookup(step), "validation": "Unavailable",
                "preparation": "Unavailable", "save": saved(steps.get(save, {})),
                "bytes": None, "seconds": None,
                "matched_key": step.get("outputs", {}).get("cache-matched-key") or "Unavailable"}

    if kind == "corpus":
        item = row(name, "restore", "save")
        if steps.get("prepare", {}).get("outcome") == "success" and type(observations.get("hit")) is bool:
            item.update(validation=observations.get("validation", "Unavailable"),
                        preparation="HIT" if observations["hit"] else "CREATED",
                        bytes=observations.get("bytes"), seconds=observations.get("seconds"))
            if not observations["hit"]:
                item["validation"] = ("INVALID → VALID" if item["validation"] == "INVALID"
                                      else "VALID (created)")
        elif steps.get("prepare", {}).get("outcome") == "failure":
            item["preparation"] = "FAILED"
        caches = [item]
    else:
        item = row("BASE binary", "restore", "save")
        valid = steps.get("valid", {}).get("outputs", {}).get("valid")
        if valid == "true":
            item.update(validation="VALID", preparation="HIT")
        elif valid == "false":
            item["validation"] = {"HIT": "INVALID", "MISS": "Not restored"}.get(
                item["lookup"], "Unavailable")
        build = steps.get("build", {}).get("outcome")
        if build == "success":
            item["preparation"] = "CREATED"
        elif build == "failure":
            item["preparation"] = "FAILED"
        if item["preparation"] in ("HIT", "CREATED"):
            try:
                item["bytes"] = sum((directory / file).stat().st_size
                                    for file in ("pysculpt", "identity.json"))
            except OSError:
                pass
        cargo = row("Cargo dependencies", "cargo-restore", "cargo-save")
        cargo.update(validation="Not performed", preparation="Not measured")
        caches = [item, cargo]
    for item in caches:
        for field in ("bytes", "seconds"):
            item[field] = number(item[field])
    return {"schema_version": 1, "repository": repository, "revision": revision,
            "seconds": number(seconds), "caches": caches}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=("start", "corpus", "base"))
    parser.add_argument("--start", type=Path, required=True)
    parser.add_argument("--observations", type=Path)
    parser.add_argument("--directory", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.kind == "start":
        args.start.write_text(json.dumps({"start": time.monotonic()}))
        return
    start = read_json(args.start).get("start")
    seconds = time.monotonic() - start if type(start) in (int, float) else None
    report = make_report(args.kind, os.environ["REPORT_REPOSITORY"],
                         os.environ["REPORT_REVISION"], os.environ.get("REPORT_NAME", ""),
                         json.loads(os.environ["CACHE_STEPS"]),
                         read_json(args.observations) if args.observations else {},
                         args.directory, seconds)
    args.output.mkdir(parents=True, exist_ok=True)
    (args.output / "cache-report.json").write_text(json.dumps(report, indent=2) + "\n")
    markdown = render(report)
    (args.output / "cache-report.md").write_text(markdown)
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as summary:
        summary.write(markdown)


if __name__ == "__main__":
    main()
