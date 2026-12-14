#!/usr/bin/env bash
# Installs the Rust toolchain of rust-toolchain.toml with rustup, then the tools listed in $TOOLS
# (crate@version, separated by spaces) with cargo-binstall, when they are missing or at another
# version. Run by the jobs of .gitea/workflows/ci.yaml, whose caches keep ~/.rustup and
# ~/.cargo/bin from one run to the next.
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"
echo "$HOME/.cargo/bin" >> "${GITHUB_PATH:-/dev/null}"

if ! command -v rustup >/dev/null; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --no-modify-path --profile minimal --default-toolchain none
fi
# Without an argument, installs the toolchain of rust-toolchain.toml with its components.
rustup toolchain install
rustc --version && cargo --version

tools=${TOOLS:-}
[ -n "$tools" ] || exit 0
missing=""
for tool in $tools; do
    crate="${tool%@*}"; version="${tool#*@}"
    bin="$crate"; [ "$crate" = typos-cli ] && bin=typos
    # Only the tools missing from the cache, or at another version, are installed: binstall
    # queries the GitHub API, which throttles the address of a self-hosted runner.
    if ! "$HOME/.cargo/bin/$bin" --version 2>/dev/null \
        | grep -Eq "(^|[^0-9.])${version//./\\.}([^0-9.]|\$)"; then
        missing="$missing $tool"
    fi
done
if [ -n "$missing" ]; then
    if ! command -v cargo-binstall >/dev/null; then
        curl -fsSL https://github.com/cargo-bins/cargo-binstall/releases/latest/download/cargo-binstall-x86_64-unknown-linux-musl.tgz \
            | tar -xz -C "$HOME/.cargo/bin"
    fi
    # shellcheck disable=SC2086 # one argument per tool
    cargo binstall --no-confirm --locked --force --disable-telemetry $missing
fi
