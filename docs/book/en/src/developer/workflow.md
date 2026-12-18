# Workflow

```mermaid
sequenceDiagram
    actor dev as Developer
    participant gitea as Gitea
    participant ci as CI
    participant claude as claude
    dev->>gitea: issue, then branch tristan/type/name
    dev->>gitea: pull request, Closes the issue
    dev->>gitea: ask claude for a review
    par
        gitea->>ci: ci.yaml: lint, hygiene, test
        gitea->>ci: image.yaml: build and check
    and
        gitea->>claude: claude-review.yaml
        claude->>gitea: findings, then approval or changes
    end
    loop each finding
        dev->>gitea: fix and push, or refuse in the thread
        dev->>gitea: ask claude for a review again
    end
    dev->>gitea: squash merge: green CI, approval on the head commit
    gitea->>ci: push on main: CI, image main
```

## Workflow

1. Each change starts from an **issue** of the forge `archive.cds74.org` (Gitea).
2. Create a branch from `main`, named `tristan/<type>/<name>`, with a `<name>` of sixteen
   characters at most (for example `tristan/feat/parser-survey`). `<type>` has three values only,
   different from the type of the commit:

   | `<type>` | For |
   |---|---|
   | `feat` | a new function |
   | `fix` | the correction of a defect |
   | `enh` | all the rest: documentation, tests, CI, tooling, refactoring |
3. Open a **pull request** that refers to the issue (`Closes #2`), assigned to its author, with the
   account **`claude` as reviewer from the creation**:

   ```sh
   tea pr create --base main --head <branch> --title "<title>" --description "<description>"
   tea pr edit <N> --add-reviewers claude
   ```

   The review request starts the workflow `claude-review.yaml`: the account `claude` reviews the
   PR and publishes its findings on the lines of the diff, then approves or requests changes.
4. Process **each finding** of the review: correct it (commit, reply in the thread) or refuse it
   with a verified reason, written in the thread. After each new push, request the review again
   (`tea pr edit <N> --add-reviewers claude`).
5. Merge when two conditions are true: the CI is green on the head commit, and `claude` approved
   this commit. The merge is a **squash**: the history of `main` stays linear, with one commit per
   PR, whose message is the title of the PR. The merge deletes the branch.

`main` is protected. Nobody pushes to it directly. The merge requires the jobs of the CI in green
and an approval of `claude`; a new push removes the approval. The repository offers the squash
merge only. Gitea proposes templates of issue and of PR (`.gitea/`).

Each PR keeps up to date, in the same branch: the public documentation (rustdoc, book), the
development plan (`docs/plan/plan-developpement.md`) and the ADRs that it touches.

### Issues processed by an agent

An agent takes an issue with the label `claude`, and takes it to the merge with the skills
`forge` (`/forge:plan`, `/forge:issue`, `/forge:unstack`). Put the label `claude` on an issue that
an agent can complete alone. An issue that needs a decision or an action of the developer (a token,
an account to create) does not get the label.

## Commit messages

The format is [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/), **in
English**. git-cliff uses it to generate the changelog:

```
<type>(<scope>): <imperative summary>

<optional body: the why rather than the how>

Closes #<n>
```

- Types: `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `build`, `ci`, `chore`.
- Scopes: `parser`, `visit`, `ngkarst`, `forge`, `cli`, `testkit`, `xtask`, `ci`, `docker`,
  `docs`.
- Example: `feat(parser): lossless reader of survey blocks`.
- The title of the PR has the same format: it becomes the message of the commit on `main`.
- No mention of an AI tool, and no `Co-Authored-By` line of this kind.

## Language

- **English**: identifiers, comments and rustdoc, comments of the configuration and CI files, help
  and messages of the command line, commit messages and PR titles.
- **French**: specifications, plan, ADRs, issues and PR descriptions.
- **Both**: the book, user guide and developer guide. The sources are in `docs/book/en/src` and
  `docs/book/fr/src`, with the same files.

A PR that changes a page of the book changes both versions. `tools/book-parity.py` compares the
two trees: same files, same summary, same sequence of headings and code blocks in each page.
`just docs` and the CI run it. The pages "Workflow" and "Quality" of the French book include
sections of `CONTRIBUTING.md`; their English version is a translation, to keep up to date with it.

`typos` checks the English spelling of the code and of the comments. It does not check the
Markdown.

## Changelog

[git-cliff](https://git-cliff.org) (`cliff.toml`) generates `CHANGELOG.md` from the titles of the
commits of `main`, thus from the titles of the PRs. Do not edit it by hand: generate it again for
each version (`git-cliff --tag vX.Y.Z --output CHANGELOG.md`).
