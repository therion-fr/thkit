#!/usr/bin/env python3
"""Parity of the two languages of the book (CONTRIBUTING.md, « Langue »).

Usage: tools/book-parity.py | tools/book-parity.py --self-test

The book exists in English (docs/book/en/src) and in French (docs/book/fr/src). The two trees must
have:

- the same Markdown files;
- the same SUMMARY.md, but for the titles: same parts, same chapters, same order, same nesting;
- in each page, the same sequence of heading levels and the same sequence of fenced blocks (by
  their language: `sh`, `text`, `mermaid`…).

The pages are read with their `{{#include file:anchor}}` resolved, as mdBook does. Prints one line
for each difference, and exits with 1 if any. `--self-test` checks the rules on the cases of
SELF_TEST.
"""

import os
import re
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BOOKS = {language: os.path.join(ROOT, "docs", "book", language, "src") for language in ("en", "fr")}

INCLUDE = re.compile(r"\{\{#include\s+([^}:\s]+)(?::([\w-]+))?\s*\}\}")
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})\s*([^\s`]*)")
HEADING = re.compile(r"^(#{1,6})\s")
SUMMARY_LINK = re.compile(r"^(\s*)(?:[-*]\s+)?\[[^\]]*\]\(([^)]*)\)")


def resolve(text, folder, depth=0):
    """The text with its `{{#include}}` replaced by the included lines (an anchor keeps the lines
    between `ANCHOR: name` and `ANCHOR_END: name`, without the lines of any anchor marker)."""
    if depth > 10:
        raise ValueError("include nested too deep")

    def replace(match):
        path = os.path.normpath(os.path.join(folder, match.group(1)))
        with open(path, encoding="utf-8") as file:
            lines = file.read().splitlines()
        anchor = match.group(2)
        if anchor:
            start = next(i for i, line in enumerate(lines) if f"ANCHOR: {anchor}" in line)
            end = next(i for i, line in enumerate(lines) if f"ANCHOR_END: {anchor}" in line)
            lines = lines[start + 1 : end]
        lines = [line for line in lines if "ANCHOR:" not in line and "ANCHOR_END:" not in line]
        return resolve("\n".join(lines), os.path.dirname(path), depth + 1)

    return INCLUDE.sub(replace, text)


def shape(text):
    """The heading levels and the fenced blocks of a page, in order: `#2` for a heading of level
    2, ````sh` for a fenced block of language `sh`."""
    items = []
    fence = None
    for line in text.splitlines():
        match = FENCE.match(line)
        if fence:
            if match and match.group(1)[0] == fence[0] and len(match.group(1)) >= len(fence):
                if not match.group(2):
                    fence = None
            continue
        if match:
            fence = match.group(1)
            items.append("```" + match.group(2))
            continue
        heading = HEADING.match(line)
        if heading:
            items.append("#" + str(len(heading.group(1))))
    return items


def summary(text):
    """The structure of a SUMMARY.md: a part (`# Title`) gives `part`, a chapter gives its
    nesting and its file. The titles are left out."""
    items = []
    for line in text.splitlines():
        if line.startswith("# ") and items:
            items.append("part")
            continue
        match = SUMMARY_LINK.match(line)
        if match:
            items.append(f"{len(match.group(1).expandtabs(4)) // 2}:{match.group(2)}")
    return items


def pages(book):
    found = set()
    for folder, _, files in os.walk(book):
        for name in files:
            if name.endswith(".md"):
                found.add(os.path.relpath(os.path.join(folder, name), book))
    return found


def compare(read):
    """Differences between the books; `read` gives the pages of a book and their resolved text."""
    problems = []
    listed = {language: read.pages(language) for language in BOOKS}
    for page in sorted(listed["en"] ^ listed["fr"]):
        missing = "fr" if page in listed["en"] else "en"
        problems.append(f"{page}: missing in {missing}")
    for page in sorted(listed["en"] & listed["fr"]):
        en, fr = read.text("en", page), read.text("fr", page)
        if page == "SUMMARY.md":
            left, right = summary(en), summary(fr)
        else:
            left, right = shape(en), shape(fr)
        if left != right:
            problems.append(f"{page}: {difference(left, right)}")
    return problems


def difference(left, right):
    for index, (a, b) in enumerate(zip(left, right)):
        if a != b:
            return f"item {index + 1}: en {a!r}, fr {b!r}"
    more = "en" if len(left) > len(right) else "fr"
    return f"{abs(len(left) - len(right))} item(s) more in {more}"


class Disk:
    def pages(self, language):
        return pages(BOOKS[language])

    def text(self, language, page):
        path = os.path.join(BOOKS[language], page)
        with open(path, encoding="utf-8") as file:
            return resolve(file.read(), os.path.dirname(path))


class Memory:
    def __init__(self, books):
        self.books = books

    def pages(self, language):
        return set(self.books[language])

    def text(self, language, page):
        return self.books[language][page]


SUMMARY_EN = "# Summary\n\n[Intro](intro.md)\n\n# User\n\n- [A](a.md)\n  - [B](b.md)\n"
SUMMARY_FR = "# Sommaire\n\n[Intro](intro.md)\n\n# Utilisateur\n\n- [A fr](a.md)\n  - [B fr](b.md)\n"

# (English book, French book, expected problems).
SELF_TEST = [
    ({"a.md": "# A\n## B\n"}, {"a.md": "# A fr\n## B fr\n"}, []),
    ({"a.md": "# A\n"}, {"a.md": "# A\n", "b.md": "# B\n"}, ["b.md: missing in en"]),
    ({"a.md": "# A\n## B\n"}, {"a.md": "# A\n### B\n"}, ["a.md: item 2: en '#2', fr '#3'"]),
    ({"a.md": "# A\n## B\n"}, {"a.md": "# A\n"}, ["a.md: 1 item(s) more in en"]),
    # A heading in a fenced block is not a heading; nested fences close on their own marker.
    ({"a.md": "# A\n```sh\n# comment\n```\n"}, {"a.md": "# A\n```sh\n# commentaire\n```\n"}, []),
    (
        {"a.md": "~~~~text\n````\n# x\n````\n~~~~\n## B\n"},
        {"a.md": "~~~~text\n````\n# y\n````\n~~~~\n## B\n"},
        [],
    ),
    (
        {"a.md": "```mermaid\nx\n```\n"},
        {"a.md": "```text\nx\n```\n"},
        ["a.md: item 1: en '```mermaid', fr '```text'"],
    ),
    ({"SUMMARY.md": SUMMARY_EN}, {"SUMMARY.md": SUMMARY_FR}, []),
    (
        {"SUMMARY.md": SUMMARY_EN},
        {"SUMMARY.md": SUMMARY_FR.replace("  - [B fr](b.md)", "- [B fr](b.md)")},
        ["SUMMARY.md: item 4: en '1:b.md', fr '0:b.md'"],
    ),
]


def self_test():
    failures = 0
    for en, fr, expected in SELF_TEST:
        got = compare(Memory({"en": en, "fr": fr}))
        if got != expected:
            failures += 1
            print(f"self-test: {en!r} / {fr!r}: expected {expected}, got {got}")
    # Includes, with an anchor, relative to the including file.
    with tempfile.TemporaryDirectory() as folder:
        with open(os.path.join(folder, "x.md"), "w", encoding="utf-8") as file:
            file.write("# Out\n<!-- ANCHOR: part -->\n## In\n<!-- ANCHOR_END: part -->\n## Out\n")
        got = shape(resolve("# Page\n\n{{#include x.md:part}}\n", folder))
        if got != ["#1", "#2"]:
            failures += 1
            print(f"self-test: include with an anchor: got {got}")
    if failures:
        sys.exit(1)
    print("book-parity: self-test passed")


def main():
    if sys.argv[1:] == ["--self-test"]:
        self_test()
        return
    if sys.argv[1:]:
        sys.exit(__doc__)
    problems = compare(Disk())
    for line in problems:
        print(line)
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
