# Quality

## Quality

`rust-toolchain.toml` pins the toolchain: `rustup` installs the right version by itself. The usual
commands go through [`just`](https://just.systems) (`cargo install --locked just`):

```sh
just tools   # installs cargo-deny, cargo-machete, typos, nextest, llvm-cov, mdbook, git-cliff
just hooks   # enables the versioned pre-commit hook (.githooks/pre-commit)
just check   # all that the CI checks: format, clippy, hygiene, Markdown, docs, tests
just         # list of the other recipes (fmt, test, cov, book, image…)
```

`just check` runs the same checks as the CI: if `just check` passes on a new clone, the CI of the
PR is green, except for the Docker image (`just image`).

The pre-commit hook checks the formatting, the spelling of the identifiers, clippy and the width
of the indexed Markdown. Do not bypass it (`git commit --no-verify`) except in rare cases: the CI
does the same checks.

`[workspace.lints]` (`Cargo.toml`) defines the common lints: `unsafe_code` forbidden, clippy
`pedantic`, and no `unwrap`/`expect`/`panic` outside the tests. Give the reason of a local
`#[allow(...)]` in a comment or in its attribute `reason`.

The errors of the libraries are typed with `thiserror`. Declare the version of each dependency
once only, in `[workspace.dependencies]`.

### Markdown format

The prose of all the Markdown files of the repository is cut at **100 columns**, except
`CHANGELOG.md`, which is generated. Only these items go past the limit: code blocks, tables, the
YAML header of a file, link definitions, and a code span or URL that cannot be cut, that ends the
line, and that a line break would not make fit. Such a token opens the line, after a list marker
(bullet or number) or a quote marker, or still goes past the limit alone. If you edit a sentence,
wrap again the whole paragraph that holds it. `tools/md-width.py` lists the lines that are too long;
`just md-width` runs it, with its self-test (`--self-test`), as the job `lint` of the CI does.
