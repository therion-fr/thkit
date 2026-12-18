# Architecture

The workspace has five library crates, the binary and the tasks of the repository. ADR-0001 sets
the cut into crates, ADR-0003 the crate of the visitors (in French).

## The crates

An arrow is a dependency of the code. The tests of each crate also use `thkit-testkit`.

```mermaid
flowchart BT
    parser["thkit-parser"]
    visit["thkit-visit"]
    ngkarst["thkit-ngkarst"]
    forge["thkit-forge"]
    cli["thkit-cli<br>(binary)"]
    xtask["xtask"]
    testkit["thkit-testkit"]
    visit --> parser
    cli --> parser
    cli --> visit
    cli --> ngkarst
    cli --> forge
    xtask --> parser
    xtask --> visit
    xtask --> forge
    xtask --> testkit
```

| Crate | Role |
|---|---|
| `thkit-parser` | lossless parser of Therion projects, syntax tree |
| `thkit-visit` | visitors of the tree: walks, edits, moves, renames, comparator |
| `thkit-ngkarst` | client of the REST API of ngkarst |
| `thkit-forge` | client of the forge behind traits (issues, branches, pull requests), tracking issue |
| `thkit-cli` | the binary `thkit` |
| `thkit-testkit` | support of the tests, not published |
| `xtask` | tasks of the repository, `cargo xtask` |

`thkit-forge` has three traits. The commands of `thkit` receive `Forge`: issues, comments of a
pull request, changed files. An editor of survey repositories also receives `Branches` and
`PullRequests`: create, list and delete a branch, read the protection of the default branch,
create, read, list and merge a pull request, read its reviews. `Gitea` implements the three
traits. The rules S-37 to S-44 of `docs/specs/spec-outil-socle.md` set these operations.

## The commands

Each command of the CI reads the tracking issue on the forge first, and writes it last. The
sequences below leave out the dry run (`--dry-run`): it reads and decides, and writes nothing.

### `link-init`

```mermaid
sequenceDiagram
    participant thkit as thkit link-init
    participant forge as Forge
    participant therion as Therion
    participant ngkarst as ngkarst
    thkit->>forge: read the tracking issue
    loop each project with an active export and no link
        thkit->>therion: export the entrances, WGS 84
        thkit->>ngkarst: cavities and entrances within 100 m
        thkit->>thkit: compare the names and the entrances
        alt one cavity stands clear of the others
            thkit->>ngkarst: create the locked folder on the cavity
            Note over thkit: write the link in the row
        else any other case
            Note over thkit: write the candidates in Proposals
        end
    end
    thkit->>forge: write the tracking issue
```

### `link-update`

```mermaid
sequenceDiagram
    participant thkit as thkit link-update
    participant forge as Forge
    participant git as Git
    participant ngkarst as ngkarst
    thkit->>forge: read the tracking issue
    thkit->>git: renames and deletions since the last commit processed
    loop each row that changed, or every row with --all
        alt new cavity, or folder missing
            thkit->>ngkarst: create the locked folder
        else other cavity
            thkit->>ngkarst: move the folder with its content
        else row removed, Do not publish, thconfig deleted
            thkit->>ngkarst: delete the folder
        end
        Note over thkit: write the last run of the row
    end
    thkit->>forge: write the rows and the last commit processed
```

### `therion-update`

```mermaid
sequenceDiagram
    participant thkit as thkit therion-update
    participant forge as Forge
    participant therion as Therion
    participant ngkarst as ngkarst
    thkit->>forge: read the tracking issue: links, last commit published
    Note over thkit: touched projects: commits since the last commit published
    loop each linked project, touched or with an empty folder
        thkit->>therion: compile in a clean copy, with the .3d model
        thkit->>ngkarst: read the folder: documents before the pass
        thkit->>ngkarst: deposit each output, the model first
        thkit->>ngkarst: delete the documents before the pass
    end
    thkit->>forge: write the report comment
    opt every touched project is published
        thkit->>forge: move the last commit published
    end
```

### `check-pr`

```mermaid
sequenceDiagram
    participant thkit as thkit check-pr
    participant git as Git
    participant forge as Forge
    participant therion as Therion
    thkit->>git: common ancestor of HEAD and origin/main
    thkit->>forge: read the tracking issue: links
    loop each project that the pull request touches
        thkit->>therion: compile in a clean copy
        thkit->>thkit: compare each versioned .xvi with the new one
    end
    opt the pull request touches a project
        thkit->>forge: write the single comment of the pull request
    end
```
