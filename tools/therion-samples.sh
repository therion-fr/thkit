#!/usr/bin/env bash
# Downloads the archive of Therion at the version of the parser (THERION_VERSION and
# THERION_SHA256 of the Dockerfile), checks its SHA-256, and extracts its samples/ folder into
# the folder given as argument. The archive is kept in that folder: a second run does not
# download it again. The CI caches the folder (.gitea/workflows/ci.yaml).
set -euo pipefail

dest=${1:?usage: tools/therion-samples.sh <folder>}
root=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^ARG THERION_VERSION=//p' "$root/Dockerfile" | head -1)
sha256=$(sed -n 's/^ARG THERION_SHA256=//p' "$root/Dockerfile" | head -1)
archive="$dest/therion-$version.tar.gz"

download() {
  curl -fsSL -o "$archive.part" "https://github.com/therion/therion/archive/refs/tags/v$version.tar.gz"
  mv "$archive.part" "$archive"
}
check() {
  echo "$sha256  $archive" | sha256sum -c --quiet - 2>/dev/null
}

mkdir -p "$dest"
[ -f "$archive" ] || download
# An archive kept from an earlier run that is damaged is downloaded again, once.
if ! check; then
  echo "bad SHA-256 for $archive: downloading it again" >&2
  download
  check || { echo "bad SHA-256 for $archive" >&2; exit 1; }
fi
rm -rf "$dest/samples"
tar xzf "$archive" -C "$dest" --strip-components=1 "therion-$version/samples"
echo "$dest/samples"
