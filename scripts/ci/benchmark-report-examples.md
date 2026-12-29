# Benchmark report presentation examples

Generated from the unchanged [v2 wire fixture](../../tests/tooling/fixtures/publication/v2-completed.json).
These are synthetic identities and artifact links from that fixture. The same
presentation helpers serve the generated Markdown and Actions summary; their
existing table columns remain unchanged. The full report additionally identifies
BASE/HEAD error transitions from detailed comparison data.

## Before

<!-- pysculpt-ci-comparison -->
### pysculpt comparison

BASE `aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa` · HEAD `bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb`

Measurements and diagnostic counts were produced by the PR comparison run.

| Project | Added / removed / changed / unchanged | Failed files BASE / HEAD | Cold time | Warm time | Cold RSS | Warm RSS | Instructions | Status |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Fixture (`cccccccccccc`) | 0 / 0 / 0 / 0 | 1 / 1 | Unavailable | Unavailable | Unavailable | Unavailable | Unavailable | Changed errors |

Fixture processing errors: base 1, head 1, unchanged 0, added 0, removed 0, changed 1. See detailed JSON.
- <code>{&quot;path&quot;: &quot;x.py&quot;, &quot;kind&quot;: &quot;parse&quot;, &quot;message&quot;: &quot;new&quot;, &quot;line&quot;: 1, &quot;column&quot;: 1}</code>
- <code>{&quot;path&quot;: &quot;x.py&quot;, &quot;kind&quot;: &quot;parse&quot;, &quot;message&quot;: &quot;old&quot;, &quot;line&quot;: 1, &quot;column&quot;: 1}</code>

[Full comparison artifacts](https://github.com/owner/repo/actions/runs/13)

## After

<!-- pysculpt-ci-comparison -->
### pysculpt comparison

BASE `aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa` · HEAD `bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb`

Measurements and diagnostic counts were produced by the PR comparison run.

| Project | Added / removed / changed / unchanged | Failed files BASE / HEAD | Cold time | Warm time | Cold RSS | Warm RSS | Instructions | Status |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Fixture (`cccccccccccc`) | 0 / 0 / 0 / 0 | 1 / 1 | Unavailable | Unavailable | Unavailable | Unavailable | N/A | No diagnostic changes; Processing errors changed |

<details>
<summary>Fixture processing errors (BASE 1 / HEAD 1)</summary>

Existing: 0; New: 0; Removed: 0; Changed: 1

Up to 3 sampled identities. The publication schema does not associate individual samples with BASE or HEAD; use detailed JSON for exact transitions.

- Changed: x&#46;py — line 1, column 1: new (parse)
- Changed: x&#46;py — line 1, column 1: old (parse)

See detailed JSON in the full comparison artifacts.

</details>

N/A: hardware instruction counters may be unavailable on GitHub-hosted runners.
Performance measurements are informational; no regression thresholds are evaluated.

[Full comparison artifacts](https://github.com/owner/repo/actions/runs/13)
