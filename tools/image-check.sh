#!/usr/bin/env bash
# Checks a thkit image: Therion of the Dockerfile, thkit, Node.js, git and git-lfs answer, and
# Therion compiles a public sample of its own sources (samples/basics, the "rabbit" cave) into PDF
# maps.
# Usage: tools/image-check.sh <image>      (just image runs it on thkit:local)
#
# No bind mount: in CI the job runs in a container that drives the Docker daemon of the host, where
# the paths of the job do not exist. The sample goes into the container through its standard input.
set -euo pipefail

image=${1:?usage: tools/image-check.sh <image>}
root=$(git rev-parse --show-toplevel)
version=$(sed -n 's/^ARG THERION_VERSION=//p' "$root/Dockerfile" | head -1)
sha256=$(sed -n 's/^ARG THERION_SHA256=//p' "$root/Dockerfile" | head -1)

# Capture the output first: `grep -q` in a pipeline stops reading at the first match, and the
# writer then dies of SIGPIPE, which fails the pipeline under pipefail.
therion_version=$(docker run --rm "$image" therion --version)
echo "$therion_version"
grep -q "^therion $version " <<<"$therion_version"
docker run --rm "$image" thkit --version
docker run --rm "$image" node --version
docker run --rm "$image" git --version
docker run --rm "$image" git lfs version

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl -fsSL -o "$work/therion.tar.gz" \
    "https://github.com/therion/therion/archive/refs/tags/v$version.tar.gz"
echo "$sha256  $work/therion.tar.gz" | sha256sum --check --strict --quiet
tar -xzf "$work/therion.tar.gz" -C "$work" --strip-components=2 "therion-$version/samples/basics"

tar -C "$work/basics" -cf - . | docker run --rm -i "$image" sh -euc '
    mkdir /sample && cd /sample && tar -xf -
    therion thconfig > /dev/null || { cat therion.log; exit 1; }
    for map in rabbit-plan.pdf rabbit-xelev.pdf; do
        test -s "$map"
        head -c 5 "$map" | grep -q "%PDF-"
    done
    ls -l *.pdf'
echo "image $image: Therion $version, thkit, Node.js, git and git-lfs; sample compiled into PDF"
