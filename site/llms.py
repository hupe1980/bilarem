"""Writes site/static/llms.txt (llmstxt.org) from the docs' front matter; --check compares."""

import pathlib
import re
import sys
import tomllib

SITE = pathlib.Path(__file__).resolve().parent
BASE = "https://hupe1980.github.io/bilarem"
GROUPS = ["Start", "Concepts", "Rules", "Process", "Reference"]
HEAD = """\
# bilarem

> Redispatch 2.0 settlement for Rust and Python: the lost energy (Ausfallarbeit) of every \
curtailed quarter hour under BilAReM (BNetzA BK6-23-241), in exact decimals, each value with \
the term and the chapter that produced it. Experimental, pre-1.0.

Install: `cargo add bilarem` (Rust), `pip install bilarem` (Python), \
`brew install hupe1980/tap/bilarem` (command line). A browser calculator settles CSV files \
without sending them anywhere.
"""
TAIL = f"""\
## Optional

- [Calculator]({BASE}/calculator/): settle and compare CSV files in the browser
- [API reference](https://docs.rs/bilarem): every type and function of the crate
- [Source](https://github.com/hupe1980/bilarem): the code, the tests and the changelog
"""


def text() -> str:
    pages = []
    for path in sorted((SITE / "content" / "docs").glob("*.md")):
        if path.name == "_index.md":
            continue
        front = re.match(r"\+\+\+\n(.*?)\n\+\+\+", path.read_text(), re.S)
        if front is None:
            raise SystemExit(f"{path}: no front matter")
        meta = tomllib.loads(front.group(1))
        group = meta.get("extra", {}).get("group")
        if group not in GROUPS:
            raise SystemExit(f"{path}: group {group!r} is none of {GROUPS}")
        pages.append((GROUPS.index(group), meta.get("weight", 100), meta, path.stem))
    out = [HEAD]
    for index, group in enumerate(GROUPS):
        lines = [
            f"- [{m['title']}]({BASE}/docs/{stem}/): {m['description']}"
            for i, _, m, stem in sorted(pages, key=lambda p: (p[0], p[1], p[2]["title"]))
            if i == index
        ]
        if lines:
            out.append(f"## {group}\n\n" + "\n".join(lines) + "\n")
    return "\n".join([*out, TAIL])


if __name__ == "__main__":
    target = SITE / "static" / "llms.txt"
    if "--check" in sys.argv[1:]:
        if target.read_text() != text():
            raise SystemExit("site/static/llms.txt is stale: run python3 site/llms.py")
    else:
        target.write_text(text())
