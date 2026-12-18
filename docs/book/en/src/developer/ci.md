# Continuous integration and Docker image

The CI runs on the forge `archive.cds74.org` (Gitea Actions). Its workflows are in
`.gitea/workflows/`.

| Workflow | Trigger | Role |
|---|---|---|
| `ci.yaml` | push to `main`, PR | jobs `lint`, `hygiene` and `test`: the checks of `just check` |
| `image.yaml` | PR that touches the image or the code, push to `main`, tag `v*` | builds, checks and publishes the Docker image |
| `claude-review.yaml` | review request to the account `claude` | review of the PR by the action of CDS74/revue-claude |

The protection of `main` requires the jobs `lint`, `hygiene` and `test` in green on the PR, and
an approval of `claude`. A new push removes the approval.

## The runner

The runner of the instance runs on vps3 (role `gitearunner` of CDS74/cds74-ansible). It offers
the label `ubuntu-latest`, served by the image `gitea/runner-images:ubuntu-latest`. This image has
`git`, `curl`, Node.js and the Docker client, but no Rust. A job drives the Docker daemon of vps3.

## The Rust jobs

Each job of `ci.yaml` runs `.gitea/install-rust.sh`:

1. The script installs `rustup`, then the toolchain of `rust-toolchain.toml`.
2. It installs with `cargo-binstall` the tools of the variable `TOOLS`, if they are missing or if
   their version is different.

The versions of the tools are in the header of `ci.yaml`, with a `# renovate:` annotation.
`actions/cache` keeps `~/.rustup`, `~/.cargo/bin` and `target/` from one run to the next.

## The parser campaign

The job `test` also runs the parser campaign on the samples of Therion (`just samples`):

1. `tools/therion-samples.sh` downloads the archive of Therion at the version of the `Dockerfile`,
   checks its SHA-256 and extracts its folder `samples/` into `target/therion`.
2. `cargo xtask parse-check target/therion/samples --strict` reads each file of the projects and
   writes it again. A file that changes or an error diagnostic makes the job fail.

The archive stays in `target/therion`: the cache of `target/` prevents a new download.

## The Docker image

The `Dockerfile` builds the image in four stages:

| Stage | Content |
|---|---|
| `therion` | Therion 6.4.1 built from the archive of the tag `v6.4.1`, SHA-256 checksum verified |
| `thkit` | the binary `thkit`, built by the Rust image of the version of `rust-toolchain.toml` |
| `node` | the binary `node` of the image `node:24-trixie-slim` |
| final | Debian 13, MetaPost, pdfTeX, libraries of Therion, `git`, `git-lfs`, then the three binaries |

```mermaid
flowchart LR
    debian["debian:trixie-slim"] --> therion["therion<br>Therion 6.4.1 from the tag v6.4.1"]
    rust["rust, version of rust-toolchain.toml"] --> thkit["thkit<br>cargo build --release"]
    node["node:24-trixie-slim"] --> nodejs["node"]
    debian --> final["final image<br>MetaPost, pdfTeX, git, git-lfs"]
    therion -- "therion" --> final
    thkit -- "thkit" --> final
    nodejs -- "node" --> final
```

The recipe of Therion is the one of the image `ngkarst-therion` of CDS74/ngkarst
(`apps/therion/Dockerfile`). The version of Therion of the argument `THERION_VERSION` must be the
one of the parser, `thkit_parser::THERION_VERSION`: the test of `cargo xtask therion-version`
checks it. The base images are pinned by their digest.

`tools/image-check.sh <image>` checks an image: `therion`, `thkit`, `node`, `git` and `git lfs`
answer, and Therion compiles the sample `samples/basics` of its sources into two PDF maps.
`just image` builds the image `thkit:local` and runs this check.

The argument `THKIT_REVISION` of the `Dockerfile` receives the commit of thkit. `image.yaml` and
`just image` give it. The commands `link-init`, `link-update` and `therion-update` print its first
eight characters at the top of their log: the image `main` keeps the version of the last release,
and only the commit tells two builds apart. `thkit -V` does not print it: `image.yaml` compares
its exact output with the version tag.

### Node.js in the image

A job that runs in the image (`container:`) runs the JavaScript actions, such as
`actions/checkout`, with the `node` of the job container. Without Node.js, `actions/checkout`
fails, and the job must clone the repository with `git` and a token. Decision: the image holds
Node.js 24, the one of the runner image. A survey repository thus keeps the usual
`actions/checkout`.

### Publication

`image.yaml` publishes the image in the registry of the forge, as `archive.cds74.org/cds74/thkit`:

| Event | Tags pushed |
|---|---|
| push to `main` | `<sha>`, `main` |
| tag `vX.Y.Z` | `<sha>`, `X.Y.Z`, `latest` |
| PR | none: build and check only |

On a tag, the job checks that `thkit -V` prints `thkit X.Y.Z`. After each publication, the job
`trial` runs in the published image, as the job of a survey repository does: it reads the image
with the credentials of the registry, does an `actions/checkout`, then compiles the sample of
Therion.

The repository reads the credentials of the registry in two Actions secrets, `REGISTRY_USER` and
`REGISTRY_TOKEN`. The play `forge.yml` of CDS74/cds74-ansible sets them, with the registry
account of ngkarst (`vault_ngkarst_registre_utilisateur`, `vault_ngkarst_registre_jeton`).

## The book online

The version of `main` of the book is online at <https://therion-fr.github.io/thkit/>, without an
account.

1. Gitea pushes the repository to the GitHub mirror `therion-fr/thkit` at each commit, and every
   8 h (push mirror, settings of the repository). The mirror holds all the branches and the tags.
2. On the mirror, `.github/workflows/pages.yaml` runs at each push on `main`. It installs mdBook
   and mdbook-mermaid at the versions of `ci.yaml`, runs `tools/book-parity.py` and
   `tools/book-build.sh`, then publishes the site on GitHub Pages.
3. The foot of each page gives the commit of the build, with its link to the mirror.

Gitea Actions reads `.gitea/workflows` and never runs `.github/workflows`. The mirror has no
issues and no PRs: all the work happens on Gitea.

The mirror logs in with a fine-grained GitHub token, limited to `therion-fr/thkit`: contents and
workflows in write. The token stays in the settings of the mirror in Gitea, never in the
repository. It expires on 2027-12-19. Before this date, create a new token and put it in the
mirror: else the site stops following `main`.
