#!/usr/bin/env bash
# Builds the book in both languages into one site (default target/book):
#   <site>/en/, <site>/fr/, <site>/theme/ (shared by both, see docs/book/en/book.toml) and the root
#   page <site>/index.html, which picks the language.
# Fails on any warning or error of mdBook. The foot of each page names the commit of the build:
# THKIT_REVISION, else GITHUB_SHA, else the HEAD of the repository.
# Usage: tools/book-build.sh [SITE]
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
site="${1:-$root/target/book}"
log="$(mktemp)"
trap 'rm -f "$log"' EXIT

rm -rf "$site"
for language in en fr; do
    mdbook build "$root/docs/book/$language" -d "$site/$language" 2>&1 | tee -a "$log"
done
cp "$root/docs/book/index.html" "$site/index.html"

revision="${THKIT_REVISION:-${GITHUB_SHA:-$(git -C "$root" rev-parse HEAD)}}"
if ! [[ "$revision" =~ ^[0-9a-f]{40}$ ]]; then
    echo "book-build: '$revision' is not a commit" >&2
    exit 1
fi
sed -i "s/@THKIT_REVISION@/$revision/" "$site/theme/lang.js"

if grep -E 'WARN|ERROR' "$log" >/dev/null; then
    echo "book-build: mdBook printed a warning or an error (above)." >&2
    exit 1
fi
echo "book-build: $site"
