#!/usr/bin/env python3
"""Validate built documentation links, metadata, discovery artifacts, and assets."""

import argparse
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import tomllib
from urllib.parse import unquote, urljoin, urlsplit
import xml.etree.ElementTree as ET

import yaml


ROOT = Path(__file__).resolve().parents[2]


class Page(HTMLParser):
    def __init__(self, path):
        super().__init__(convert_charrefs=True)
        self.path = path
        self.ids = set()
        self.links = []
        self.meta = {}
        self.canonical = None
        self.title = ""
        self.structured = []
        self.in_title = False
        self.in_structured = False
        self.buffer = ""
        self.feed(path.read_text())

    def handle_starttag(self, tag, attributes):
        attrs = dict(attributes)
        if "id" in attrs:
            self.ids.add(attrs["id"])
        if tag == "title":
            self.in_title = True
        if tag == "meta":
            self.meta[attrs.get("name", attrs.get("property"))] = attrs.get("content")
        if tag == "link" and attrs.get("rel") == "canonical":
            self.canonical = attrs.get("href")
        if tag == "script" and attrs.get("type") == "application/ld+json":
            self.in_structured = True
            self.buffer = ""
        for key in ("href", "src"):
            if attrs.get(key):
                self.links.append(attrs[key])
        if attrs.get("srcset"):
            self.links.extend(item.strip().split()[0] for item in attrs["srcset"].split(","))

    def handle_endtag(self, tag):
        if tag == "title":
            self.in_title = False
        if tag == "script" and self.in_structured:
            self.structured.append(json.loads(self.buffer))
            self.in_structured = False

    def handle_data(self, value):
        if self.in_title:
            self.title += value
        if self.in_structured:
            self.buffer += value


def check(site):
    config = tomllib.loads((ROOT / "zensical.toml").read_text())["project"]
    base = config["site_url"]
    origin = urlsplit(base)
    if base != "https://mrkazzila.github.io/pysculpt/":
        raise ValueError("Unexpected production site URL")
    pages = {path: Page(path) for path in sorted(site.rglob("*.html"))}
    if not pages:
        raise ValueError("No built HTML pages; build the site first")

    def local_target(url):
        parsed = urlsplit(url)
        if (parsed.scheme, parsed.netloc) != (origin.scheme, origin.netloc):
            return None
        if not parsed.path.startswith(origin.path):
            raise ValueError(f"Link escapes the /pysculpt/ base path: {url}")
        target = site / unquote(parsed.path.removeprefix(origin.path))
        if target.is_dir():
            target /= "index.html"
        target = target.resolve()
        if not target.is_relative_to(site) or not target.is_file():
            raise ValueError(f"Missing local target: {url}")
        if parsed.fragment and target in pages and unquote(parsed.fragment) not in pages[target].ids:
            raise ValueError(f"Missing HTML anchor: {url}")
        return target

    canonicals = set()
    titles = set()
    descriptions = set()
    for path, page in pages.items():
        relative = path.relative_to(site).as_posix()
        route = relative.removesuffix("index.html") if relative.endswith("index.html") else relative
        url = urljoin(base, route)
        for link in page.links:
            local_target(urljoin(url, link))
        # Google Search Console's root verification file is a static response.
        if path.name == "404.html" or (
            path.parent == site
            and re.fullmatch(r"google[0-9a-f]+\.html", path.name)
            and path.read_text().strip() == f"google-site-verification: {path.name}"
        ):
            continue
        if page.canonical != url:
            raise ValueError(f"{path}: expected canonical {url}, got {page.canonical}")
        description = page.meta.get("description")
        if not description or description in descriptions:
            raise ValueError(f"{path}: missing or duplicate description")
        if not page.title or page.title in titles:
            raise ValueError(f"{path}: missing or duplicate title")
        if page.meta.get("robots") != "index, follow":
            raise ValueError(f"{path}: unexpected crawler directives")
        for key in ("og:title", "og:description", "og:type", "og:image", "twitter:card"):
            if not page.meta.get(key):
                raise ValueError(f"{path}: missing social metadata {key}")
        if page.meta.get("og:url") != url:
            raise ValueError(f"{path}: social URL disagrees with canonical")
        image = local_target(page.meta["og:image"])
        if not image or image.stat().st_size == 0:
            raise ValueError(f"{path}: missing social card")
        if not any(item.get("@type") == "TechArticle" and item.get("url") == url for item in page.structured):
            raise ValueError(f"{path}: missing valid TechArticle structured data")
        titles.add(page.title)
        descriptions.add(description)
        canonicals.add(url)

    sitemap = ET.parse(site / "sitemap.xml")
    locations = {node.text for node in sitemap.findall(".//{*}loc")}
    if locations != canonicals:
        raise ValueError(f"Sitemap/canonical mismatch: {locations ^ canonicals}")
    for url in locations:
        local_target(url)
    robots = (site / "robots.txt").read_text()
    if f"Sitemap: {base}sitemap.xml" not in robots or "Disallow: /" in robots:
        raise ValueError("robots.txt must advertise the production sitemap and permit crawling")

    llms = (site / "llms.txt").read_text(encoding="utf-8").splitlines()
    if (
        len(llms) < 7
        or llms[:2] != ["# pysculpt", ""]
        or not llms[2].startswith("> ")
        or llms[3:6] != ["", "## Docs", ""]
    ):
        raise ValueError("llms.txt must have a project title, summary, and Docs list")
    llms_urls = set()
    for line in llms[6:]:
        entry = re.fullmatch(r"- \[[^\]]+\]\((https://[^\s)]+)\): \S.*", line)
        if not entry:
            raise ValueError(f"Invalid llms.txt entry: {line}")
        url = entry[1]
        if url.split("#", 1)[0] not in canonicals:
            raise ValueError(f"Noncanonical llms.txt documentation link: {url}")
        local_target(url)
        if url in llms_urls:
            raise ValueError(f"Duplicate llms.txt link: {url}")
        llms_urls.add(url)
    if not (site / "search.json").is_file():
        raise ValueError("Missing native full-text search index")
    json.loads((site / "search.json").read_text())
    json.loads((site / "json-schema-v1.json").read_text())

    # Check source metadata, not just the site's fallback descriptions.
    count = 0
    for path in (ROOT / "docs").rglob("*.md"):
        if "explanations" in path.parts:
            continue
        text = path.read_text()
        if not text.startswith("---\n"):
            raise ValueError(f"{path}: missing front matter")
        meta = yaml.safe_load(text.split("---\n", 2)[1])
        if not all(isinstance(meta.get(key), str) and meta[key].strip() for key in ("title", "description")):
            raise ValueError(f"{path}: title and description are required")
        prose = re.sub(r"^```[^\n]*\n.*?^```\s*$", "", text, flags=re.M | re.S)
        if len(re.findall(r"^# ", prose, re.M)) != 1:
            raise ValueError(f"{path}: expected one primary heading")
        count += 1
    if count != len(canonicals):
        raise ValueError(f"Expected {count} published pages, found {len(canonicals)}")
    for path in site.rglob("*"):
        if path.is_symlink() or any(part in {".maintainer", "AGENTS.md", ".git", "requirements.txt", "check_site.py"} for part in path.relative_to(site).parts):
            raise ValueError(f"Unexpected private/tooling artifact: {path}")
    print(f"Verified {count} pages: titles, descriptions, links and anchors, assets, canonicals, sitemap, social cards, structured data, search index, and {len(llms_urls)} llms.txt targets")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("site", nargs="?", type=Path, default=ROOT / "site")
    args = parser.parse_args()
    try:
        check(args.site.resolve(strict=True))
    except (ValueError, KeyError, OSError, ET.ParseError) as error:
        parser.exit(1, f"Documentation site check failed: {error}\n")
