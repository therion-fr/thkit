#!/usr/bin/env bash
# Builds the book in both languages into one site (default target/book):
#   <site>/en/, <site>/fr/, <site>/theme/ (shared by both, see docs/book/en/book.toml) and the root
#   page <site>/index.html, which picks the language.
# Fails on any warning or error of mdBook. Usage: tools/book-build.sh [SITE]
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

if grep -E 'WARN|ERROR' "$log" >/dev/null; then
    echo "book-build: mdBook printed a warning or an error (above)." >&2
    exit 1
fi
echo "book-build: $site"
