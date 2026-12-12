# Release verification and reusable tools

Run commands from the repository root with Python 3.11+ and a locked release build. The independent M2, M3 and M4 CLI acceptance suites live in `demo/`. The resource acceptance report records the supported limits, test results and four real-world corpora. [Final report](RESOURCE_PROTECTION_FINAL_REPORT.md)

## Benchmarks and output checks

For a standalone Unix benchmark, run `python3 -B demo/m2_measure.py target/release/pysculpt`. It generates small, dense, 300-file and 3,000-file workloads, checks source preservation and reports wall time and peak parent RSS. Additional arguments are exported project directories. RSS units follow the platform's wait4 implementation.

For paired comparisons, place two absolute binary symlinks named A (reference) and T (candidate) in a fresh scratch directory. Use release builds with comparable compilers, dependencies and resource policies. The harness writes synthetic Python files there.

```sh
work=$(mktemp -d)
mkdir -p "$work/bin"
ln -s /absolute/path/to/reference/pysculpt "$work/bin/A"
ln -s "$PWD/target/release/pysculpt" "$work/bin/T"
CASES='n300 n3000 dense' python3 -B docs/qa/performance_harness/run.py "$work" A T
python3 -B docs/qa/performance_harness/hardening_evidence.py "$work" A T
```

- `run.py` compares exit status, diagnostic counts and output hashes and fingerprints the corpus before and after timing. It rotates binary order, warms up three times and prints median, p95 and sample standard deviation in milliseconds over 20 runs. To time a real corpus, export its pinned revision to `$work/data/faststream-clean`, `payment-processing`, `shortener_url_api` or `layer-arch` and select that name in `CASES`.
- `hardening_evidence.py` checks text and JSON byte equivalence, error paths, custom order, source preservation, terminal color and broken pipes on Unix. Its dense single-file fixture exercises the file-wide work limit.
- `hardening_faults.py` checks worker recovery after SIGKILL on macOS and compares JSON on the dense fixture. After the evidence command above, run `CASES=n10000 python3 -B docs/qa/performance_harness/run.py "$work"` to generate inputs without timing them, then `python3 -B docs/qa/performance_harness/hardening_faults.py "$work"`.

## Resource regression inputs

`resource_protection/fixtures.py` exposes `cases()`, yielding (name, Python source) pairs for wide literals, signatures, calls, indentation and expression boundaries. The production boundary assertions run with `cargo test --locked --all-features`. The standalone Ruff token counter can be built as an example in a disposable copy using the project lockfile.

```sh
probe=$(mktemp -d)
cp -R Cargo.toml Cargo.lock src docs "$probe/"
mkdir "$probe/examples"
cp docs/qa/resource_protection/total_tokens.rs "$probe/examples/"
cargo run --manifest-path "$probe/Cargo.toml" --locked --release --example total_tokens -- path/to/input.py
```

Recover the 24 previously rejected files using read access to both upstream Git repositories. The script reads blobs directly from the pinned commits and checks every SHA-256 before writing to a new directory. No checkout of the historical revisions is required.

```sh
git clone https://github.com/ag2ai/faststream.git "$work/faststream"
git clone https://github.com/mrKazzila/payment-processing.git "$work/payments"
python3 -B docs/qa/resource_protection/recover.py "$work/faststream" "$work/payments" "$work/recovered"
```

The manifest identifies each input. The measurements retain corpus revisions and fingerprints, source and binary hashes, calibration, repeated-worker memory samples and timing series. To reproduce a corpus hash, sort regular Python files by relative path as path components, then hash the concatenation of each UTF-8 POSIX path, a zero byte and the binary SHA-256 of its contents. The historical absolute checkout path used in FastStream's text fingerprint is recorded in the archive. [Input manifest](resource_protection/manifest.json) · [Total-work measurements](resource_protection/total-work-measurements.json) · [Width measurements](resource_protection/width-measurements.json) · [Historical binary fingerprints](performance_harness/hardening_results/fingerprints.json)

## Local archive

The maintainer's local archive is `~/Archives/pysculpt/v0.1.0-checkpoint-2026-12-13/`. Original reports, raw logs, experimental patches, the source bundle and prototype harnesses retain their repository-relative paths under `docs/qa/`. Frozen source snapshots, driver scripts and raw run results live under `experiments/`. To recover an item, locate its relative path in `SHA256SUMS`, verify the archive with `shasum -a 256 -c SHA256SUMS` from its root and copy that item into a scratch directory. Availability depends on retaining this local archive.
