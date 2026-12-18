# thkit common commands: `just` (list), `just check` (everything the CI checks).

set shell := ["bash", "-euo", "pipefail", "-c"]

# List the recipes.
default:
    @just --list --unsorted

# Every CI check (format, clippy, hygiene, Markdown width, docs, tests, parser campaign).
check: fmt-check clippy hygiene md-width docs test samples

# Format the code.
fmt:
    cargo fmt --all

# Check formatting without changing files.
fmt-check:
    cargo fmt --all --check

# Clippy lints for the workspace (warnings are errors).
clippy:
    cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

# Dependency licences and security, unused dependencies, spelling.
hygiene:
    cargo deny --locked check
    cargo machete
    typos

# The prose of the Markdown files is cut at 100 columns (CONTRIBUTING.md).
md-width:
    tools/md-width.py --self-test
    tools/md-width.py

# Tests (nextest) and doctests.
test *args:
    cargo nextest run --workspace --all-features --locked --no-tests=pass {{args}}
    cargo test --doc --workspace --all-features --locked

# Parser campaign on the samples of Therion (downloaded once into target/therion): every file
# is written back unchanged, without any error diagnostic.
samples:
    tools/therion-samples.sh target/therion
    cargo xtask parse-check target/therion/samples --strict

# Code coverage; `just cov --open` opens the HTML report.
cov *args:
    cargo llvm-cov clean --workspace
    cargo llvm-cov nextest --workspace --all-features --no-tests=pass --html {{args}}

# Build the book in both languages into target/book, check their parity, build the rustdoc (no
# warnings allowed).
docs:
    tools/book-parity.py --self-test
    tools/book-parity.py
    tools/book-build.sh
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked

# Serve the book of one language with live reload (http://localhost:3000): `just book fr`. The
# language switch needs the whole site: `just docs`, then open target/book/index.html.
book lang="en":
    mdbook serve docs/book/{{lang}} --open

# Build the Docker image (Therion and thkit) and check it: `just image` tags it thkit:local.
image tag="thkit:local":
    cargo xtask therion-version
    docker build --build-arg THKIT_REVISION="$(git rev-parse HEAD)" -t {{tag}} .
    tools/image-check.sh {{tag}}

# Install the development tools used by the recipes. mdbook-mermaid takes the version of the CI
# (MDBOOK_MERMAID_VERSION of ci.yaml): the vendored mermaid.min.js and mermaid-init.js of
# docs/book/theme come from this version.
tools:
    cargo install --locked cargo-deny cargo-machete typos-cli cargo-nextest cargo-llvm-cov mdbook git-cliff
    cargo install --locked "mdbook-mermaid@$(sed -n 's/^  MDBOOK_MERMAID_VERSION: "\(.*\)"$/\1/p' .gitea/workflows/ci.yaml)"

# Enable the versioned pre-commit hook (.githooks/).
hooks:
    git config core.hooksPath .githooks
    @echo "pre-commit hook enabled."
