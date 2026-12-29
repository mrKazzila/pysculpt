"""Run an observation-only comparison on Linux with GNU time."""

import argparse
from collections import Counter
import json
import os
from pathlib import Path
import platform
import re
import shutil
import signal
import statistics
import subprocess
import tempfile
import time

try:
    from .publish_comparison import error_details, status_label, safe_text, INSTRUCTION_NOTE
    from .corpus_cache import checkout
except ImportError:
    from publish_comparison import error_details, status_label, safe_text, INSTRUCTION_NOTE
    from corpus_cache import checkout

ITERATIONS = 3
TIMEOUT = 90
COUNTERS = ("discovered_files", "checked_files", "failed_files", "violation_count", "error_count")
COMPLETED = {"ok", "processing_error"}
MEASURES = ("cold_seconds", "warm_seconds", "cold_rss_kib", "warm_rss_kib", "warm_instructions")


def normalized_path(value, root):
    if value is None:
        return None
    if not isinstance(value, str):
        raise ValueError("invalid diagnostic path")
    path = Path(value)
    return path.relative_to(root).as_posix() if path.is_relative_to(root) else path.as_posix()


def integer(value, minimum=0):
    if type(value) is not int or value < minimum:
        raise ValueError("invalid diagnostic counter or coordinate")
    return value


def span(value):
    start, end = integer(value["start"]), integer(value["end"])
    if end < start:
        raise ValueError("invalid diagnostic range")
    return start, end


def string(value, nullable=False):
    if not isinstance(value, str) and not (nullable and value is None):
        raise ValueError("invalid diagnostic text")
    return value


def declaration(value):
    return (
        string(value["name"], nullable=True), string(value["category"]),
        span(value["range"]), integer(value["line"], 1), integer(value["column"], 1),
    )


def parse_report(raw, code, root):
    report = json.loads(raw)
    if integer(report["schema_version"]) != 1:
        raise ValueError("unsupported diagnostic schema")
    counts = {name: integer(report["summary"][name]) for name in COUNTERS}
    violations, errors = report["violations"], report["errors"]
    if not isinstance(violations, list) or not isinstance(errors, list):
        raise ValueError("diagnostic arrays required")
    if (len(violations) != counts["violation_count"] or len(errors) != counts["error_count"]
            or counts["discovered_files"] != counts["checked_files"] + counts["failed_files"]
            or code != (2 if errors else 1 if violations else 0)):
        raise ValueError("inconsistent diagnostic counts or exit code")
    findings = Counter()
    for item in violations:
        string(item["rule_name"])
        string(item["message"])
        path = normalized_path(string(item["path"]), root)
        key = (path, string(item["scope"], nullable=True), declaration(item["element"]),
               declaration(item["preceding"]), string(item["rule_id"]))
        findings[key] += 1
    processing = []
    for item in errors:
        processing.append({
            "kind": string(item["kind"]), "path": normalized_path(item["path"], root),
            "message": string(item["message"]).replace(str(root) + "/", ""),
            "range": span(item["range"]) if item["range"] is not None else None,
            "line": integer(item["line"], 1) if item["line"] is not None else None,
            "column": integer(item["column"], 1) if item["column"] is not None else None,
        })
    return counts, findings, sorted(processing, key=lambda e: json.dumps(e, sort_keys=True))


def differences(base, head):
    added, removed = head - base, base - head
    changed = []
    old_by_location = {}
    for previous in removed:
        old_by_location.setdefault(previous[:-1], []).append(previous)
    for current in sorted(added, key=repr):
        for previous in sorted(old_by_location.get(current[:-1], []), key=repr):
            count = min(added[current], removed[previous])
            if count:
                changed.append({"before": previous, "after": current, "count": count})
                added[current] -= count
                removed[previous] -= count
    return {"added": list((+added).elements()), "removed": list((+removed).elements()),
            "unchanged": (base & head).total(), "changed_rules": changed}


def error_comparison(base, head):
    """Compare multisets; pair changed details deterministically by file path."""
    encode = lambda item: json.dumps(item, sort_keys=True)
    old, new = Counter(map(encode, base)), Counter(map(encode, head))
    added, removed = new - old, old - new
    changed = []
    for current in sorted(added):
        item = json.loads(current)
        for previous in sorted(removed):
            prior = json.loads(previous)
            if isinstance(item, dict) and isinstance(prior, dict) and item.get("path") == prior.get("path"):
                count = min(added[current], removed[previous])
                if count:
                    changed.append({"before": prior, "after": item, "count": count})
                    added[current] -= count
                    removed[previous] -= count
    return {"base": len(base), "head": len(head), "unchanged": (old & new).total(),
            "added": [json.loads(k) for k in sorted(added) for _ in range(added[k])],
            "removed": [json.loads(k) for k in sorted(removed) for _ in range(removed[k])],
            "changed": changed}


def execute(command, cwd, env, timeout=TIMEOUT):
    start = time.monotonic()
    with subprocess.Popen(command, cwd=cwd, env=env, start_new_session=True,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
        try:
            stdout, stderr = process.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            process.communicate()
            return "timeout", None, b"", "", None
    elapsed = time.monotonic() - start
    return ("ok" if process.returncode in (0, 1, 2) else
            "crash" if process.returncode < 0 or process.returncode >= 128 else "unexpected_exit",
            process.returncode, stdout, stderr[-1000:].decode(errors="replace"), elapsed)


def sample(binary, root, cache, config, scratch, env):
    rss = scratch / "rss"
    rss.unlink(missing_ok=True)
    command = [str(binary), "check", ".", "--config", str(config),
               "--output-format", "json", "--cache-dir", str(cache)]
    status, code, raw, stderr, elapsed = execute(
        ["/usr/bin/time", "-f", "%M", "-o", str(rss), *command], root, env
    )
    result = {"status": status, "exit_code": code, "stderr": stderr}
    try:
        if status != "ok":
            return result, None
        parsed = parse_report(raw, code, root)
    except (ValueError, KeyError, TypeError) as error:
        result.update(status="malformed_output", detail=str(error))
        return result, None
    try:
        peak = int(rss.read_text().splitlines()[-1])
    except (OSError, ValueError, IndexError):
        peak = None
    result.update(seconds=elapsed, rss_kib=peak if peak and peak > 0 else None)
    if code == 2:
        result["status"] = "processing_error"
    return result, parsed


def instructions(perf, binary, root, cache, config, env):
    if not perf:
        return None
    status, _, _, stderr, _ = execute(
        [perf, "stat", "-x", ",", "-e", "instructions", "--", str(binary),
         "check", ".", "--config", str(config), "--output-format", "json",
         "--cache-dir", str(cache)], root, env,
    )
    if status == "ok":
        for line in stderr.splitlines():
            fields = line.split(",")
            if len(fields) >= 3 and fields[2] == "instructions" and fields[0].isdigit():
                return int(fields[0]) or None
    return None


def measure(project, root, binaries, config, scratch, env, perf):
    runs = {role: {"cold": [], "warm": [], "warm_instructions": [], "issues": []}
            for role in binaries}
    diagnostics = {}
    for iteration in range(ITERATIONS):
        order = list(binaries) if iteration % 2 == 0 else list(reversed(binaries))
        for role in order:
            with tempfile.TemporaryDirectory(dir=scratch) as empty:
                cache = Path(empty)
                for phase in ("cold", "warm"):
                    result, parsed = sample(binaries[role], root, cache, config, scratch, env)
                    runs[role][phase].append(result)
                    if parsed is not None:
                        if role in diagnostics and diagnostics[role] != parsed:
                            runs[role]["issues"].append("diagnostic output varied between runs")
                        diagnostics[role] = parsed
                    if phase == "cold" and result["status"] not in COMPLETED:
                        runs[role]["warm"].append({"status": "warmup_failed"})
                        break
                else:
                    if result["status"] in COMPLETED:
                        runs[role]["warm_instructions"].append(
                            instructions(perf, binaries[role], root, cache, config, env))
    for role, run in runs.items():
        run["samples"] = {}
        for phase in ("cold", "warm"):
            for key, unit in (("seconds", "seconds"), ("rss_kib", "rss_kib")):
                values = [sample.get(key) if sample["status"] in COMPLETED else None
                          for sample in run[phase]]
                run["samples"][f"{phase}_{unit}"] = median(values)
        run["samples"]["warm_instructions"] = median(run["warm_instructions"])
        if role in diagnostics:
            run["counts"], _, run["processing_errors"] = diagnostics[role]
    comparable = all(role in diagnostics and not runs[role]["issues"]
                     and all(item["status"] in COMPLETED
                             for item in runs[role]["cold"] + runs[role]["warm"]
                             if item["status"] != "warmup_failed")
                     for role in binaries)
    report = {**project, "runs": runs, "diagnostics": None, "file_count_delta": None}
    if comparable:
        report["diagnostics"] = differences(diagnostics["base"][1], diagnostics["head"][1])
        report["file_count_delta"] = {
            field: diagnostics["head"][0][field] - diagnostics["base"][0][field]
            for field in COUNTERS[:3]
        }
    return report


def median(values):
    return statistics.median(values) if len(values) == ITERATIONS and None not in values else None


def error_examples(base, head):
    unique = {json.dumps(item, sort_keys=True): item for item in base + head if isinstance(item, dict)}
    return [{key: value[:160] if isinstance(value, str) else value
             for key, value in unique[identity].items() if key in ("path", "kind", "message", "line", "column")}
            for identity in sorted(unique)[:3]]


def publication(project):
    base, head = (project["runs"][role] for role in ("base", "head"))
    diag = project["diagnostics"]
    same_workload = (diag is not None
                     and all(count == 0 for count in project["file_count_delta"].values())
                     and Counter(json.dumps(e, sort_keys=True) for e in base["processing_errors"])
                     == Counter(json.dumps(e, sort_keys=True) for e in head["processing_errors"]))
    delta = {key: percent(base["samples"][key], head["samples"][key]) if same_workload else None
             for key in MEASURES}
    statuses = {sample["status"] for run in (base, head) for phase in ("cold", "warm")
                for sample in run[phase]} - {"ok"}
    statuses.discard("processing_error")
    errors = None
    if diag is not None:
        errors = error_comparison(base["processing_errors"], head["processing_errors"])
        if errors["changed"] or (errors["added"] and errors["removed"]):
            statuses.add("changed_errors")
        elif errors["added"]:
            statuses.add("new_errors")
        elif errors["removed"]:
            statuses.add("errors_resolved")
        elif errors["base"]:
            statuses.add("unchanged_errors")
        if any(project["file_count_delta"].values()):
            statuses.add("workload_changed")
        project["processing_error_comparison"] = errors
    if base["issues"] or head["issues"]:
        statuses.add("unstable_output")
    return {"name": project["name"], "revision": project["revision"],
            "delta_percent": delta, "statuses": sorted(statuses),
            "processing_error_examples": error_examples(base.get("processing_errors", []), head.get("processing_errors", [])),
            "failed_files": [run.get("counts", {}).get("failed_files") for run in (base, head)],
            "processing_error_counts": None if errors is None else {
                "base": errors["base"], "head": errors["head"], "unchanged": errors["unchanged"],
                "added": len(errors["added"]), "removed": len(errors["removed"]),
                "changed": sum(item["count"] for item in errors["changed"])},
            "diagnostics": [len(diag["added"]), len(diag["removed"]),
                            sum(change["count"] for change in diag["changed_rules"]),
                            diag["unchanged"]] if diag is not None else None,
            "checked_files_delta": project["file_count_delta"]["checked_files"]
            if project["file_count_delta"] is not None else None}


def percent(base, head):
    return round(100 * (head / base - 1), 2) if base and head is not None else None


def markdown(projects, summaries, metadata):
    rows = ["# pysculpt comparison", "",
            f"BASE `{safe_text(metadata['base_sha'])}` · HEAD `{safe_text(metadata['head_sha'])}`", "",
            "| Project | Diagnostics added / removed / changed | Failed files BASE / HEAD | Cold time | Warm time | Cold RSS | Warm RSS | Warm instructions | Status |",
            "|---|---:|---:|---:|---:|---:|---:|---:|---|"]
    for project, summary in zip(projects, summaries, strict=True):
        diag = summary["diagnostics"]
        counts = " / ".join(map(str, diag[:3])) if diag is not None else "Unavailable"
        values = [f"{value:+.2f}%" if value is not None else ("N/A" if key == "warm_instructions" else "Unavailable")
                  for key, value in summary["delta_percent"].items()]
        rows.append("| " + " | ".join([
            f"{safe_text(project['name'])} (`{safe_text(project['revision'][:12])}`)", counts,
            " / ".join(str(v) if v is not None else "Unavailable" for v in summary.get("failed_files", [None, None])), *values,
            status_label(summary),
        ]) + " |")
    for project, summary in zip(projects, summaries, strict=True):
        transitions = None
        if project.get("processing_error_comparison") is not None:
            diff = project["processing_error_comparison"]
            transitions = []
            for change in diff["changed"][:3]:
                transitions.extend([("Changed (BASE)", change["before"]),
                                    ("Changed (HEAD)", change["after"])])
            transitions.extend((label, e) for key, label in (("added", "New"), ("removed", "Removed"))
                               for e in diff[key][:3])
            old = Counter(json.dumps(e, sort_keys=True) for e in project["runs"]["base"]["processing_errors"])
            new = Counter(json.dumps(e, sort_keys=True) for e in project["runs"]["head"]["processing_errors"])
            transitions.extend(("Existing", json.loads(e)) for e in sorted(old & new)[:3])
            transitions = [(label, {k: v[:160] if isinstance(v, str) else v for k, v in e.items()})
                           for label, e in transitions[:3] if isinstance(e, dict)]
        rows.extend(error_details(summary, transitions))
    rows += ["", f"Median of {ITERATIONS} pairs. Timeout {TIMEOUT}s per invocation.",
             "Times are wall-clock seconds, RSS is peak KiB, and hardware instructions are optional.",
             INSTRUCTION_NOTE, "Performance measurements are informational; no regression thresholds are evaluated.",
             "Cold starts with an empty pysculpt cache. Warm reuses that cache. OS page caches are shared."]
    if "run_id" in metadata:
        rows += ["", "[Full comparison artifacts](https://github.com/mrKazzila/pysculpt/"
                 f"actions/runs/{int(metadata['run_id'])})"]
    body = "\n".join(rows) + "\n"
    if len(body) > 60000:
        raise ValueError("comparison report exceeds the rendering limit")
    return body


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for role in ("base", "head"):
        parser.add_argument(f"--{role}", type=Path, required=True)
        parser.add_argument(f"--{role}-sha", required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--pr", type=int, required=True)
    parser.add_argument("--run-id", type=int, required=True)
    parser.add_argument("--attempt", type=int, required=True)
    parser.add_argument("--rust-version", help="Rust toolchain used to build both binaries")
    parser.add_argument("--corpus", type=Path, default=Path(__file__).with_name("corpus.json"))
    parser.add_argument("--corpus-cache", type=Path)
    args = parser.parse_args()
    projects = json.loads(args.corpus.read_text())
    metadata = {key: getattr(args, key) for key in ("base_sha", "head_sha", "pr", "run_id", "attempt")}
    if any(not re.fullmatch(r"[a-f0-9]{40}", metadata[key]) for key in ("base_sha", "head_sha")):
        parser.error("base and head must be full commit SHAs")
    binaries = {role: getattr(args, role).resolve(strict=True) for role in ("base", "head")}
    env = {**os.environ, "LC_ALL": "C", "TZ": "UTC", "NO_COLOR": "1"}
    perf = shutil.which("perf")
    if perf and subprocess.run([perf, "stat", "-e", "instructions", "--", "true"],
                               capture_output=True, timeout=10).returncode:
        perf = None
    with tempfile.TemporaryDirectory() as directory:
        scratch = Path(directory)
        config = scratch / "pysculpt.toml"
        config.write_text("")
        reports = []
        for project in projects:
            name, repository, revision = (project[key] for key in ("name", "repository", "revision"))
            if (not re.fullmatch(r"[A-Za-z0-9 -]{1,60}", name)
                    or not re.fullmatch(r"[\w.-]+/[\w.-]+", repository)
                    or not re.fullmatch(r"[a-f0-9]{40}", revision)):
                parser.error("invalid corpus definition")
            print(f"Measuring {name} at {revision}", flush=True)
            root = scratch / "corpus"
            checkout(repository, revision, root, args.corpus_cache or scratch / "bundles")
            reports.append(measure(project, root, binaries, config, scratch, env, perf))
            shutil.rmtree(root)
    summaries = [publication(report) for report in reports]
    args.output.mkdir(parents=True, exist_ok=True)
    (args.output / "comparison.json").write_text(json.dumps({
        "schema_version": 2, **metadata, "iterations": ITERATIONS, "timeout_seconds": TIMEOUT,
        "units": {"wall_time": "seconds", "rss": "KiB", "instructions": "count"},
        "runner": {"system": platform.system(), "kernel": platform.release(),
                   "architecture": platform.machine(), "rust_version": args.rust_version},
        "configuration": {"build_profile": "release", "rules": "built-in defaults",
                          "cold_cache": "empty", "warm_cache": "reused from cold sample"},
        "perf_available": bool(perf), "projects": reports, "summaries": summaries,
    }, indent=2) + "\n")
    (args.output / "publication.json").write_text(json.dumps({
        "schema_version": 2, "outcome": "completed", **metadata, "projects": summaries,
    }) + "\n")
    (args.output / "comparison.md").write_text(markdown(projects, summaries, metadata))


if __name__ == "__main__":
    main()
