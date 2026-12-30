# Documentation authoring

The public website is generated from `docs/` using [Zensical](https://zensical.org/docs/).
The configuration is `zensical.toml`. Existing installation, configuration, JSON,
recognition, and style-guide pages remain the authoritative references. New
tutorials link to them. `rule-reference/` avoids an output-directory case collision
with the existing `RULES.md` on case-insensitive filesystems. Offline rule help in
`docs/explanations/` is embedded in the binary and excluded from the site.

## Environment and preview

Documentation tooling requires Python 3.12. It is separate from application
dependencies and package builds. From the repository root:

```sh
uv venv --python 3.12 .venv-docs
uv pip sync --python .venv-docs/bin/python --require-hashes scripts/docs/requirements.txt
.venv-docs/bin/zensical serve
```

On Windows, use `.venv-docs/Scripts/python.exe` and
`.venv-docs/Scripts/zensical.exe`. The preview server prints its address. Preview
uses the local root; production metadata intentionally uses the public
`https://mrkazzila.github.io/pysculpt/` URL. Use a static preview under that prefix
when checking deployment paths.

## Build and validate

```sh
cargo build --locked
.venv-docs/bin/python scripts/docs/check_examples.py target/debug/pysculpt
.venv-docs/bin/zensical build --clean --strict
.venv-docs/bin/python scripts/docs/check_site.py
```

The output is `site/`. Zensical checks Markdown links and anchors in strict mode.
The additional checker verifies built HTML links, assets, per-page metadata,
canonical and sitemap agreement, social cards, JSON-LD, the native search index,
and generated `llms.txt` targets. It checks files locally; it does not claim that
external websites or the live deployment are reachable. It does not replace
browser checks for search, themes, or responsive layout.

Mark representative Python fences with an expected lint result:

````markdown
<!-- pysculpt-example: exit=1 rules=PSC001 -->
```python
class Service:
    def _prepare(self): pass
    def run(self): pass
```
````

Use `exit=0 rules=none` for passing examples. These examples are checked by the
actual CLI in temporary directories, without executing Python or changing source.
The example checker also loads TOML snippets through the CLI, parses YAML/JSON
blocks, checks documented options against CLI help, compares default order groups
with `init --stdout`, and exercises initialization and custom ordering.

## Dependencies and generated output

Edit `requirements.in` deliberately and regenerate the full hash-locked dependency
set with the pinned resolver used by this repository's release tooling:

```sh
uvx uv==0.14.0 pip compile scripts/docs/requirements.in --python-version 3.12 --universal --generate-hashes --output-file scripts/docs/requirements.txt
```

Do not commit `site/`, `.venv-docs/`, or `.cache/`. Native Zensical search,
syntax highlighting, palette switching, code copying, social cards, and LLM text
exports are configured directly. No frontend framework, custom CSS, or custom
client-side JavaScript is used. System fonts avoid browser font-service requests;
native social-card generation downloads its font at build time on a cold cache.
The only template override adds Schema.org `TechArticle` / `SoftwareApplication`
JSON-LD and a discoverable `llms.txt` link. No analytics or tracking is configured.

`llms.txt`, linked Markdown copies, and `llms-full.txt` are regenerated from the
selected pages by Zensical, so no separate text copies need editing. The full
export is enabled because the native generator maintains it without extra tooling.
These files are navigation aids, not promises of indexing or model training.

## CI

The mandatory `Tooling` job in `CI / Checks` validates the documentation and
executable examples on pull requests, pushes, and reusable CI calls. Its result
feeds the existing `Check All` aggregate without changing required check names.
The Tooling job has a 20-minute budget for its Python checks, Rust example build,
and site validation.
The `Docs / Deploy Pages` workflow builds relevant pushes to `main` with the same
`build.sh` entry point, then deploys the official Pages artifact in a separate
job using the `github-pages` environment and Pages/OIDC permissions. Build jobs
have read-only repository access; pull requests cannot deploy. One deployment
concurrency group prevents competing runs. Manual dispatch validates a build but
does not deploy. The main-branch production build intentionally repeats validation
so deployment uses its own freshly checked artifact; build logic is shared.
Existing release and package-publishing workflows are unchanged.

Keep private acceptance reports, maintenance checklists, deployment procedures,
and SEO audits outside public documentation in the maintainer workspace. The site
build reads only `docs/`; never add private materials there.
