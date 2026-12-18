# Image archive.cds74.org/cds74/thkit: Therion 6.4.1, MetaPost and pdfTeX, Node.js, git, git-lfs
# and the thkit binary, for the CI of a cave survey repository (`container:` of a Gitea Actions job).
#   docker build -t thkit:local .        # or: just image
# Published by .gitea/workflows/image.yaml; checked by tools/image-check.sh.
#
# Therion 6.4.1 exactly, built as the ngkarst-therion image of CDS74/ngkarst builds it
# (apps/therion/Dockerfile): from the archive of the tag v6.4.1, whose SHA-256 is the one the
# release publishes (sha256-v6.4.1.txt); therion alone, without loch, xtherion, thbook or tests.
# The build fails when `therion --version` does not print 6.4.1, and THERION_VERSION must be
# thkit_parser::THERION_VERSION (cargo xtask therion-version).
#
# Node.js runs the JavaScript actions (actions/checkout…) that a job runs inside this image: the
# runner executes them with the `node` of the job container (docs/book/en/src/developer/ci.md).

ARG DEBIAN=debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
# The Rust version of rust-toolchain.toml.
ARG RUST=rust:1.100.0-slim-trixie@sha256:24516ae4487ab804e3db145c93f7240e58e225587ab9b7c62ea31a218727bf67
ARG NODE=node:24-trixie-slim@sha256:dba4ec110a0d6a2f5c030319586a231e634325e344b80577e25f9cbf303aa6f7

FROM ${DEBIAN} AS therion
ARG THERION_VERSION=6.4.1
ARG THERION_SHA256=f8c62beac7ee6fe05a97545969ba70affe8659732b2191cdf0fea1382d913220
RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates curl cmake ninja-build g++ python3 pkg-config tcl \
    libfmt-dev libproj-dev libmagick++-dev \
  && rm -rf /var/lib/apt/lists/*
WORKDIR /src
RUN curl -fsSL -o therion.tar.gz "https://github.com/therion/therion/archive/refs/tags/v${THERION_VERSION}.tar.gz" \
  && echo "${THERION_SHA256}  therion.tar.gz" | sha256sum -c - \
  && tar xzf therion.tar.gz --strip-components=1 \
  && cmake -G Ninja -S . -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr/local \
    -DBUILD_LOCH=OFF -DBUILD_XTHERION=OFF -DBUILD_THBOOK=OFF -DBUILD_TESTING=OFF \
  && cmake --build build --target therion \
  && cmake --install build --component th-runtime

FROM ${RUST} AS thkit
WORKDIR /src
# Without rust-toolchain.toml: the toolchain of the image is the pinned one, and rustup would
# otherwise try to add the components of the file (rustfmt, clippy) that a build does not use.
COPY Cargo.toml Cargo.lock ./
COPY .cargo .cargo
COPY crates crates
# The commit of thkit: the commands print it at the head of their log. Declared here, so that a new
# commit does not invalidate the layers above.
ARG THKIT_REVISION=
RUN cargo build --release --locked -p thkit-cli && cp target/release/thkit /usr/local/bin/thkit

FROM ${NODE} AS node

FROM ${DEBIAN}
ARG THERION_VERSION=6.4.1
# MetaPost and pdfTeX for the PDF maps; shared libraries of therion; git for the jobs; git-lfs
# for the images that a survey repository keeps in Git LFS (thkit gets those that Therion reads).
RUN apt-get update \
  && apt-get install -y --no-install-recommends texlive-metapost texlive-binaries \
    libproj25 libmagick++-7.q16-5 libfmt10 git git-lfs ca-certificates \
  && rm -rf /var/lib/apt/lists/*
COPY --from=therion /usr/local/bin/therion /usr/local/bin/therion
COPY --from=therion /usr/local/etc/therion.ini /usr/local/etc/therion.ini
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=thkit /usr/local/bin/thkit /usr/local/bin/thkit
RUN cd /tmp && therion --version | tee /dev/stderr | grep -q "^therion ${THERION_VERSION}" && rm -f /tmp/therion.log \
  && node --version && git --version && git lfs version && thkit --version
LABEL org.opencontainers.image.source="https://archive.cds74.org/CDS74/thkit" \
  org.opencontainers.image.licenses="AGPL-3.0-only" \
  org.opencontainers.image.description="Therion ${THERION_VERSION}, MetaPost, pdfTeX, Node.js, git, git-lfs and thkit"
