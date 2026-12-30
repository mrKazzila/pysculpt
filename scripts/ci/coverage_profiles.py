"""Strictly merge one dataset and generate all source coverage reports from it."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from scripts.ci.coverage_summary import render, render_health


def merge_profiles(profdata, ordinary, excluded, merged, health):
    profiles = sorted(ordinary.glob("*.profraw"))
    exclusions = sorted(excluded.glob("*.profraw"))
    # The one known child can write at most one byte to this dedicated path.
    expected = [path for path in exclusions
                if path.name == "init-fsize.profraw" and path.stat().st_size <= 1]
    profiles.extend(path for path in exclusions if path not in expected)
    health.update(profiles_discovered=len(profiles) + len(expected),
                  expected_excluded_profiles=len(expected))
    if not profiles:
        raise ValueError("No ordinary LLVM profiles were discovered")

    def merge(inputs):
        manifest = merged.with_suffix(".inputs")
        manifest.write_text("".join(f"{path.resolve()}\n" for path in inputs), encoding="utf-8")
        result = subprocess.run(
            [profdata, "merge", "-sparse", "-failure-mode=any", "-f", manifest, "-o", merged],
            capture_output=True, text=True, check=False,
        )
        if result.stderr:
            sys.stderr.write(result.stderr)
        return result.returncode == 0 and not result.stderr

    # LLVM accepts zero-length inputs alongside valid profiles without a warning.
    empty = [path for path in profiles if path.stat().st_size == 0]
    for path in empty:
        print(f"Invalid empty LLVM profile: {path}", file=sys.stderr)
    if empty or not merge(profiles):
        invalid = [str(path) for path in profiles if path in empty or not merge([path])]
        health.update(unexpected_invalid_profiles=len(invalid), invalid_profile_paths=invalid)
        merged.unlink(missing_ok=True)
        raise ValueError("Strict LLVM profile merge failed")
    health["profiles_merged"] = len(profiles)


def worker_counts(report):
    dataset, = report["data"]
    counts = {"worker_run": 0, "stdin_read_field": 0}
    for function in dataset["functions"]:
        # Rust v0 mangling includes the module/function names with length prefixes.
        name = function["name"]
        if "8pysculpt6worker3run" in name:
            counts["worker_run"] += function["count"]
        if "8pysculpt6worker10read_field" in name and "StdinLock" in name:
            counts["stdin_read_field"] += function["count"]
    return counts


def generate(profdata, build, binary, output):
    health = {"measurement_status": "FAILED", "profiles_discovered": 0,
              "profiles_merged": 0, "expected_excluded_profiles": 0,
              "unexpected_invalid_profiles": 0}
    output.parent.mkdir(parents=True, exist_ok=True)
    try:
        # cargo-llvm-cov reuses this indexed profile when no raw profiles are at
        # the target directory root. Every renderer gets the same strict merge.
        merged = build / f"{Path.cwd().resolve().name}.profdata"
        ordinary = build / "raw"
        for profile in build.glob("*.profraw"):
            profile.rename(ordinary / profile.name)
        merge_profiles(profdata, ordinary, build / "expected-loss", merged, health)
        with tempfile.TemporaryDirectory(dir=build) as temp:
            reports = Path(temp)
            render_cmd = ["cargo", "llvm-cov", "report", "--failure-mode", "any", "--object", binary]
            for flags in (["--json", "--output-path", reports / "coverage.json"],
                          ["--lcov", "--output-path", reports / "lcov.info"],
                          ["--html", "--output-dir", reports]):
                subprocess.run([*render_cmd, *flags], check=True)
            data = json.loads((reports / "coverage.json").read_text(encoding="utf-8"))
            counts = worker_counts(data)
            health["parser_worker_execution"] = counts
            if counts["worker_run"] < 1 or counts["stdin_read_field"] < 4:
                raise ValueError(f"Missing parser worker execution counters: {counts}")
            health["measurement_status"] = "COMPLETE"
            data["profile_health"] = health
            (reports / "coverage.json").write_text(json.dumps(data) + "\n", encoding="utf-8")
            (reports / "summary.md").write_text(render(data) + "\n", encoding="utf-8")
            write_health(reports, health)
            reports.rename(output)
        return 0
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        health.update(measurement_status="FAILED", error=str(error))
        output.mkdir(exist_ok=True)
        (output / "summary.md").write_text(render_health(health) + "\n", encoding="utf-8")
        write_health(output, health)
        print(error, file=sys.stderr)
        return 1


def write_health(output, health):
    (output / "profile-health.json").write_text(json.dumps(health, indent=2) + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profdata", type=Path)
    parser.add_argument("build", type=Path)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    return generate(args.profdata, args.build, args.binary, args.output)


if __name__ == "__main__":
    raise SystemExit(main())
