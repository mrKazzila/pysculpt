from pathlib import Path
import os, sys, subprocess as sp, statistics as st, time, hashlib, re, json

if len(sys.argv) < 2:
    sys.exit("usage: run.py WORKDIR [BINARY_NAME ...]")
base = Path(sys.argv[1]).resolve()
(base / "data").mkdir(parents=True, exist_ok=True)
selected = os.environ.get("CASES", "").split()
os.chdir(base / "data")
names = []


def make(name, files):
    if selected and name not in selected:
        return
    root = Path(name)
    root.mkdir(exist_ok=True)
    for i, src in enumerate(files):
        (root / f"f{i:05}.py").write_text(src)
    names.append(name)


for n in (1, 100, 300, 1000, 3000, 10000):
    make("n" + str(n), ["class A: pass\n"] * n)
for n in (500, 2000):
    make(
        "methods" + str(n),
        ["class A:\n" + "".join(f"    def f{i}(self): pass\n" for i in range(n))],
    )
make(
    "dense",
    ["def _first(): pass\n" + "".join(f"def f{i}(): pass\n" for i in range(5000))],
)
make(
    "nested",
    [
        "from enum import Enum\nclass A:\n    class B(Enum):\n        X=1\n    def _p(self): pass\n    def f(self): pass\n"
    ]
    * 100,
)
make("padding", ["class A: pass\n#" + "x" * 500000 + "\n"])
names.extend(name for name in ("faststream-clean", "shortener_url_api", "layer-arch",
                                "payment-processing", "faststream-common") if Path(name).is_dir())


def digest():
    h = hashlib.sha256()
    for f in sorted(Path(".").rglob("*.py")):
        if f.is_file():
            h.update(str(f).encode() + b"\0" + hashlib.sha256(f.read_bytes()).digest())
    return h.hexdigest()


if not sys.argv[2:]:
    sys.exit(0)
for name in selected or names:
    os.chdir(base / "data" / name)
    before = digest()
    series = {}
    for b in sys.argv[2:]:
        cmd = [str(base / "bin" / b), "check", "--color", "never"]
        r = sp.run(cmd, capture_output=True)
        expected = int(name in {"nested", "dense", "shortener_url_api", "layer-arch",
                                "payment-processing", "faststream-clean", "faststream-common"})
        assert r.returncode == expected, (name, b, r.returncode, r.stderr[:300])
        series[b] = (
            cmd,
            r.returncode,
            len(re.findall(rb": PSC00[12] ", r.stdout)),
            hashlib.sha256(r.stdout + r.stderr).hexdigest(),
            [],
        )
    for b, (_, code, count, sha, _) in series.items():
        reference = series.get("A")
        if reference and reference[1] == code:
            assert (count, sha) == reference[2:4], (name, b)
    for i in range(23):
        keys = list(series)
        for b in keys[i % len(keys) :] + keys[: i % len(keys)]:
            cmd, code, *_, times = series[b]
            t = time.perf_counter_ns()
            r = sp.run(cmd, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
            elapsed = (time.perf_counter_ns() - t) / 1e6
            assert r.returncode == code
            if i >= 3:
                times.append(elapsed)
    assert before == digest()
    for b, (_, code, count, sha, t) in series.items():
        print(
            name,
            b,
            code,
            count,
            sha,
            round(st.median(t), 3),
            round(sorted(t)[18], 3),
            round(st.stdev(t), 3),
            before,
            flush=True,
        )
