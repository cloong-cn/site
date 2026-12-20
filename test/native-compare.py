"""Compare the public URL and SEO contracts of two builds of the same inputs."""
from html.parser import HTMLParser
import json
from pathlib import Path
import sys
from xml.etree import ElementTree as XML


class Page(HTMLParser):
    def __init__(self, page):
        super().__init__()
        self.values = {}
        self.anchors = set()
        self.types = []
        self.pending = None
        self.feed(page.read_text())
        self.close()

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == "link" and attrs.get("rel") == "canonical":
            self.values["canonical"] = attrs["href"]
        if tag == "meta" and attrs.get("name") == "description":
            self.values["description"] = attrs["content"]
        if tag in ("h2", "h3") and "id" in attrs:
            self.anchors.add(attrs["id"])
        if tag == "title" or tag == "script" and attrs.get("type") == "application/ld+json":
            self.pending = tag

    def handle_data(self, data):
        if self.pending == "title":
            self.values["title"] = data
        if self.pending == "script":
            self.types.append(json.loads(data)["@type"])

    def handle_endtag(self, tag):
        if tag == self.pending:
            self.pending = None


def paths(out):
    return {p.relative_to(out) for p in out.rglob("*.html")}


def sitemap(out):
    return {url.findtext("{*}loc"): url.findtext("{*}lastmod")
            for url in XML.parse(out / "sitemap.xml").getroot()}


def feed(out):
    return [(item.findtext("link"), item.findtext("guid"),
             [tag.text for tag in item.findall("category")]) for item in XML.parse(out / "rss.xml").findall("channel/item")]


old, new = map(Path, sys.argv[1:])
assert paths(old) and paths(old) == paths(new), paths(old) ^ paths(new)
assert sitemap(old) == sitemap(new), sitemap(old).items() ^ sitemap(new).items()
assert feed(old) == feed(new), "RSS links, identifiers or categories differ"
for path in sorted(paths(old)):
    a, b = Page(old / path), Page(new / path)
    assert a.values == b.values, (path, a.values, b.values)
    assert a.types == b.types, (path, a.types, b.types)
    assert not a.anchors - b.anchors, (path, a.anchors - b.anchors)
print(f"Matched {len(paths(old))} pages, {len(sitemap(old))} sitemap URLs and {len(feed(old))} feed items")
