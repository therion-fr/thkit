# Local integration tests

Four `cargo xtask` tasks and two manual procedures check thkit on survey repositories, against
Therion, against the forge and against ngkarst. They do not run in the CI: they read survey
repositories and write on the forge. Run them by hand before you merge a change of the parser, of
the tracking issue or of the links.

## Parser on a repository: `parse-check`

The task reads each file of the projects of a repository, writes it again and lists the
diagnostics. The guide [The Therion parser](parser.md) describes it. The CI runs it on the samples
of Therion only.

## Reader against Therion: `reader-check`

The task compares the files that the parser reaches with the files that Therion 6.4.1 opens. It
needs the local image `thkit:local` (`just image`).

```sh
just image
cargo xtask reader-check ~/src/archive.cds74.org/SCASSE/sous-dine
cargo xtask reader-check <repository> --exclude old --jobs 4
```

The task does three checks:

1. The reader walks the repository and finds the projects and the fragments.
2. Each file that holds a `source` command belongs to a project. If not, the task reports it as a
   forgotten `thconfig`.
3. Therion reads each project in a container, under `strace`. The files that it opens for reading
   must be the files of the reader.

The container mounts the repository read-only and works on a tree of symbolic links. The
configuration files lose their `export` commands there: Therion reads the data and writes no
output. The sketches and the images (`.xvi`, `.png`…) are left out of the comparison. The task
deletes its work folder `/tmp/thkit-reader-check-<pid>` in all cases, failure included: it keeps
nothing of the checked repository.

When Therion fails before the end of the reading, the task compares only the files that it opened.
The summary separates two cases: the reader reports a problem (a missing inclusion, for example),
or it reports nothing. In the second case, the task lists the projects and does not exit with an
error: Therion can stop on a data error during the reading. Examine this list by hand.

The task exits with an error if a forgotten `thconfig` or a difference of files remains. It keeps
nothing of the checked repository.

## Language of the tracking issue

`thkit_forge::tracking::Language` (`Fr` by default, `En`) holds the labels of the issue: title,
introduction, section titles, table headers, lines of the state (rules S-27, S-28, S-31). The
parser reads the language at the first section title. `Tracking::language` keeps it, and `render`
writes it: an existing issue stays in its language. `sync` and `sync_with` receive the language of
an issue that they open, and ignore it otherwise. To add a language:

1. Add a value to `Language`, a constant `Labels` and the line of `Language::labels`.
2. Add the value to `Language::ALL` and to `FromStr`.
3. Add a round-trip test, on the model of `each_language_reads_back_what_it_writes`.

The states of the column of the last run are not translated: the engines of `link-update` and of
`therion-update` read them again as machine words (`ok `, `error:`, `absent`).

## Tracking issue against the forge: `tracking-trial`

The task plays the tracking issue on the private trial repository `CDS74/thkit-essai`:

```sh
GITEA_TOKEN=<token> cargo xtask tracking-trial CDS74/thkit-essai
```

1. The first pass opens the issue, in English (`Language::En`): the edits of the task write the
   English labels.
2. The task edits the issue as a human does: a cavity on one row, the box `Do not publish` on the
   other.
3. The second pass reads the issue again, keeps the edit and writes the new states.
4. The third pass writes nothing.
5. `thkit status` shows the issue, does not change it and prints the token neither on stdout nor
   on stderr. If the command fails, the failure message adds its stderr, without the token.
6. The task closes the issue.

The token must be able to write the issues of the repository (scope `write:issue`). If the
repository already has an open tracking issue, the task stops: close it first.

## Compilation against Therion: `compile-check`

The task compiles each project of a repository as `therion-update` and `check-pr` do: in a clean
copy, with the export of the `.3d` model. It lists the projects that do not compile, with the
first error line, and the outputs of more than 25 MB. It writes neither on the forge nor on
ngkarst. It needs the local image `thkit:local`.

```sh
just image
cargo xtask compile-check ~/src/archive.cds74.org/SCASSE/sous-dine
cargo xtask compile-check <repository> --only zone-5 --exclude old
```

On `sous-dine`, 6 projects of 25 do not compile: missing file, network not connected, missing
image, error of pdfTeX or of MetaPost. Three of them, compiled by hand in a simple copy of the
repository, fail in the same way: these defects are those of the projects, not of the tool. Read
the list again with the developer.

## Links against ngkarst: `link-init --dry-run`

This procedure checks the links on the repositories of the SCASSE, against a test instance of
ngkarst. It has no `xtask` task: it runs the tool itself. It writes on the forge and on ngkarst
unless you give `--dry-run`, so start with `--dry-run`.

```sh
just image
export GITHUB_SERVER_URL=https://archive.cds74.org GITHUB_REPOSITORY=<owner>/<trial repository>
export GITEA_TOKEN=… NGKARST_URL=https://<test instance> NGKARST_TOKEN=ngk_…
cargo run -p thkit-cli -- link-init --repo ~/src/archive.cds74.org/SCASSE/sous-dine \
  --docker-image thkit:local --dry-run
```

Read the report again with the developer: count the sure links, the waiting rows and the errors.
For the full check, on a trial repository and a preview of ngkarst:

1. `link-init` creates the tracking issue and the folders of the sure links.
2. Change the cavity of a row in the issue, then run `link-update`: the folder changes cavity.
3. Tick `Do not publish`: `link-update` deletes the folder.
4. Rename a `thconfig` with `git mv`, commit, run `link-update`: the folder keeps its content and
   the row keeps its link.
5. Run `link-update` again: no write.

## Publication against ngkarst: `therion-update --dry-run`

This procedure checks the publication on a trial repository and a preview of ngkarst. It writes
on the forge and on ngkarst unless you give `--dry-run`. First do `link-init` and `link-update` on
the trial repository: a project is published only if it has a link.

```sh
cargo run -p thkit-cli -- therion-update --repo <trial repository> --docker-image thkit:local \
  --all --dry-run
```

The report lists, for each project, the documents that a pass would deposit, the documents that it
would discard and the number of documents that it would delete. For the full check:

1. `therion-update --all` deposits the outputs in the folders and writes the report comment on
   the tracking issue.
2. Run `therion-update --all` again: the documents are replaced, the folder keeps its uuid, and
   there is no duplicate.
3. A PDF of more than 25 MB is discarded and named in the report.
4. Break a `thconfig` (a missing inclusion), commit, run `therion-update`: the folder keeps its old
   documents, the report holds the extract of the log, the command exits with the code 1 and the
   last commit published (line `Last published commit:`) does not move.
5. `check-pr --pr <n> --dry-run`: the report shows a stale `.xvi` when you change a data file and
   do not compile the versioned drawing again.
