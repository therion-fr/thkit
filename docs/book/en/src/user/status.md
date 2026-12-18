# `thkit status`: what thkit sees in a repository

`thkit status` prints what thkit reads in a survey repository: the Therion projects, their files
and exports, and the tracking issue on the forge. It changes nothing: neither a file nor the
issue.

```sh
thkit status              # the repository of the current folder
thkit status --repo path  # another repository
```

## Projects

thkit takes as a project each file that declares at least one `source` and that no other file
loads:

- a file named `thconfig`, `thconfig…` (`thconfig.1`, `thconfigpdc`), `….thconfig`, `….thcfg` or
  `….thc`;
- a file without an extension, less than 1 MiB, with a `source` command (`Moussiere`).

A candidate that another candidate loads with `input` is a fragment (a shared layout, for
example). A candidate without any `source` is a fragment too. A backup copy is never a candidate:
its name ends with `.old`, `.bak`, `.orig`, `~`, ` copy`, ` - Copie` or ` - Copy`, or starts with
`Copie de ` or `Copy of `.

For each project, thkit follows `input`, `source` and `import` as Therion 6.4.1 does, and lists:

- the exports, with the output file (the default name of Therion if `-o` is missing);
- the files that Therion reads, `therion.ini` of the folder of the `thconfig` included;
- the inclusions that it does not find, with the paths that it tried;
- the warnings: a file that it cannot read, a recursive inclusion, an unknown encoding.

Therion runs from the folder of the `thconfig`: thkit resolves the paths the same way.

## Example

```text
repository: /home/me/survey
ngkarst: https://scasse.ngkarst.example (.thkit.toml)
projects: 1, fragments: 1
  fragment layout.thconfig

zone/P9/cavite.thconfig
  exports: 2
    map plan pdf -> zone/p9.pdf
    model loch -> zone/P9/cave.lox (default name)
  files: 3
    zone/P9/cavite.thconfig
    layout.thconfig
    zone/P9/cavite.th
  missing: 1
    zone/P9/cavite.th:1: `data/gone` not found
      tried zone/P9/data/gone
      tried zone/P9/data/gone.th
      tried zone/P9/data/gone.th2

tracking issue: #12 https://archive.cds74.org/scasse/survey/issues/12
  links: 1
    zone/P9/cavite.thconfig: cavity 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09, published, last run: ok
  proposals: 0
  last processed commit: 3f2a9c1
```

## Configuration: `.thkit.toml`

The file `.thkit.toml`, at the root of the repository, is optional. An unknown key stops thkit
with a message that names it.

```toml
[ngkarst]
# Address of the ngkarst instance of the organisation.
url = "https://scasse.ngkarst.example"

[scan]
# Folders, relative to the root, that thkit does not read.
exclude = ["old", "drafts"]

[tracking]
# Language of the tracking issue that thkit opens: "fr" (default) or "en".
language = "fr"
```

## Environment

| Variable | Use |
|---|---|
| `NGKARST_URL` | address of ngkarst; it wins over `[ngkarst] url` |
| `NGKARST_TRUSTED_HOSTS` | hosts that may come from `.thkit.toml` over `https`, split by commas |
| `NGKARST_TOKEN` | token of the service account of ngkarst (`link-init`, `link-update`) |
| `GITHUB_SERVER_URL` | address of the forge, set by the CI |
| `GITHUB_REPOSITORY` | `owner/name` of the repository, set by the CI |
| `GITEA_TOKEN` | token of the forge, to read the tracking issue (`link-init` and `link-update` also write it) |

Without `GITHUB_SERVER_URL`, `GITHUB_REPOSITORY` or `GITEA_TOKEN`, `thkit status` does not read
the tracking issue and says which variable is missing. thkit never prints a token.

## The tracking issue

The tracking issue is the single place where a human links a project to a cavity of ngkarst.
thkit finds it by an invisible marker in its text, not by its title. The title is `thkit : liens
entre projets Therion et ngkarst` in French, and `thkit: links between Therion projects and
ngkarst` in English.

| Section (English) | Section (French) | Content |
|---|---|---|
| `## Links` | `## Liens` | one row per project: the cavity (its UUID or its address on ngkarst), the box `Do not publish`, the last run |
| `## Proposals` | `## Propositions` | the cavities that thkit proposes; to accept one, write its cavity in the row of `## Links` |
| `## State` | `## État` | the last commit that thkit processed |

The columns of the table are `thconfig`, `Cavity`, `Do not publish` and `Last run` in English, and
`thconfig`, `Cavité`, `Ne pas publier` and `Dernier passage` in French. The rest of this guide
uses the English names.

thkit opens the issue in French. To open it in English, set `language = "en"` in the section
`[tracking]` of `.thkit.toml`, or give `--language en` to `thkit link-init`. The option wins over
the key. The language counts only when thkit opens the issue: an issue that exists keeps its
language, and thkit reads and writes it in that language. To change the language of an issue,
close it and run `thkit link-init` again. The words of the column of the last run (`ok`,
`waiting`, `absent`) stay the same in both languages.

Edit the cavity and the box `Do not publish` by hand: thkit keeps these cells. thkit writes the
other cells, adds a row for a new project and marks `absent` the row of a project that has gone.
If thkit cannot read a section, it stops and gives the address of the issue.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | success |
| 1 | error: configuration, reading of the repository, forge, tracking issue |
| 2 | usage error of the command line |
