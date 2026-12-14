#!/usr/bin/env python3
"""Lines of Markdown prose longer than 100 columns (CONTRIBUTING.md, « Mise en forme du Markdown »).

Usage: tools/md-width.py [FILE...] | tools/md-width.py --self-test

Without a file, every Markdown file that Git tracks, but the generated CHANGELOG.md. Columns are
characters, not bytes. Skipped: fenced code blocks, table rows, the YAML front matter, link
reference definitions, and a line whose overflow is one code span or URL that ends it and that a
line break would not fit: it opens the line, after a list or quote marker, or still overflows on a
line of its own. Prints `file:line: length` for each other line,
and exits with 1 if any. `--self-test` checks these rules on the cases of SELF_TEST.
"""

import os
import re
import subprocess
import sys

WIDTH = 100
GENERATED = {"CHANGELOG.md"}


def files():
    listed = subprocess.run(
        ["git", "ls-files", "-z", "*.md"], capture_output=True, check=True, text=True
    ).stdout
    return [path for path in listed.split("\0") if path and path not in GENERATED]


def unbreakable(line):
    """Whether the overflow is one code span or URL that cannot be cut nor moved: the token
    covers the first column past the width, nothing that could go to the next line follows it,
    and moving it to the next line would not help (it starts the line, after a list or quote
    marker, or overflows on a line of its own)."""
    for match in re.finditer(r"`[^`]+`|<?https?://[^\s)>]+>?", line):
        if match.start() <= WIDTH < match.end():
            alone = not line[: match.start()].strip(" -*+>0123456789.)")
            if not alone and len(line) - match.start() <= WIDTH:
                return False
            return " " not in line[match.end() :].strip()
    return False


def check(path):
    found = []
    with open(path, encoding="utf-8") as text:
        lines = text.read().split("\n")
    fence = None
    front = bool(lines) and lines[0] == "---"
    for number, line in enumerate(lines, 1):
        if front:
            if number > 1 and line == "---":
                front = False
            continue
        stripped = line.lstrip()
        marker = re.match(r"(`{3,}|~{3,})", stripped)
        if marker:
            if fence is None:
                fence = marker.group(1)[0] * len(marker.group(1))
            # A closing fence is bare: ```rust opens a nested block, it does not close one.
            elif stripped.startswith(fence) and not stripped.rstrip().lstrip(fence[0]):
                fence = None
            continue
        if fence is not None or len(line) <= WIDTH:
            continue
        if stripped.startswith("|") or re.match(r"\[[^\]]+\]:\s", stripped):
            continue
        if unbreakable(line):
            continue
        found.append(f"{path}:{number}: {len(line)}")
    return found


PROSE = " ".join(["mot"] * 24)

# Cases of the self-test: a Markdown text, and the numbers of the lines that it reports.
SELF_TEST = [
    ("prose", f"{PROSE} {PROSE}\n", [1]),
    ("short prose", "Une ligne courte.\n", []),
    ("front matter", f"---\ndescription: {PROSE} {PROSE}\n---\n{PROSE} {PROSE}\n", [4]),
    ("code block", f"```sh\n{PROSE} {PROSE}\n```\n", []),
    # A fence with an info string inside a block is content, not its end.
    (
        "fence with info string inside a block",
        f"```text\n```rust\n{PROSE} {PROSE}\n```\n{PROSE} {PROSE}\n",
        [5],
    ),
    (
        "nested fence",
        f"````markdown\n```rust\n{PROSE} {PROSE}\n```\n````\n{PROSE} {PROSE}\n",
        [6],
    ),
    ("tilde fence", f"~~~\n{PROSE} {PROSE}\n~~~\n", []),
    ("table", f"| {PROSE} | {PROSE} |\n", []),
    ("link definition", f"[ref]: https://example.org/{'a' * 120}\n", []),
    ("movable span", f"{PROSE} `foo_bar`.\n", [1]),
    ("span that opens the line", f"`{'y' * 110}`\n", []),
    # Spans that fit on a line of their own, but already open their list item or quote.
    ("span after a bullet", f"- `{'y' * 97}`\n", []),
    ("span after a star bullet", f"* `{'y' * 97}`\n", []),
    ("span after a quote marker", f"> `{'y' * 97}`\n", []),
    ("span after a numbered item", f"1. `{'y' * 96}`\n", []),
    ("span after a plus bullet", f"+ `{'y' * 97}`\n", []),
    ("span after an ordered item", f"12) `{'y' * 96}`\n", []),
    ("span followed by prose", f"`{'y' * 98}` et la suite\n", [1]),
    ("long URL that ends the line", f"Voir https://example.org/{'a' * 110}\n", []),
]


def self_test():
    """Checks the rules on the cases of SELF_TEST; prints each case that fails."""
    import tempfile

    failed = 0
    with tempfile.TemporaryDirectory() as folder:
        for name, text, expected in SELF_TEST:
            path = os.path.join(folder, "case.md")
            with open(path, "w", encoding="utf-8") as file:
                file.write(text)
            found = [int(line.split(":")[-2]) for line in check(path)]
            if found != expected:
                print(f"self-test {name}: lines {found}, expected {expected}")
                failed += 1
    return 1 if failed else 0


def main():
    if sys.argv[1:] == ["--self-test"]:
        return self_test()
    paths = sys.argv[1:]
    if not paths:
        # The tracked files of the whole repository, wherever the script runs from.
        root = subprocess.run(
            ["git", "rev-parse", "--show-toplevel"], capture_output=True, check=True, text=True
        ).stdout.strip()
        os.chdir(root)
        paths = files()
    found = [line for path in paths for line in check(path)]
    for line in found:
        print(line)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
