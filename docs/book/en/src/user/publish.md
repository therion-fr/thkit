# `thkit therion-update` and `thkit check-pr`: publish and check the outputs

`thkit therion-update` compiles the projects that a push changed, and publishes their outputs on
ngkarst. `thkit check-pr` compiles the projects that a pull request changes, and reports what it
finds in one comment of the pull request. `therion-update` needs the links of
[`link-init` and `link-update`](links.md): it publishes a project only if its row in the tracking
issue holds a cavity. `check-pr` warns about a project without a link.

Both commands need `GITHUB_SERVER_URL`, `GITHUB_REPOSITORY` and `GITEA_TOKEN` (it writes the issue
and the comments). `therion-update` also needs `NGKARST_TOKEN` and the address of ngkarst
(`NGKARST_URL`, or `.thkit.toml` with `NGKARST_TRUSTED_HOSTS`, as for the links). `check-pr` calls
nothing on ngkarst.

## What the commands do

Each project is compiled in a clean copy of the repository. The copy has no `.git` folder and no
`therion.ini`, and the commands remove the `system` commands of the project from it. The commands
add one export, a `.3d` model, to the exports of the project. Therion runs for ten minutes at most
on one project. The repository does not change.

`therion-update` does this for each linked project that the commits touched:

1. It compiles the project.
2. It deposits the outputs in the folder of the project on ngkarst.
3. It deletes the documents that the folder held before the pass, sub-folders included.

The pass replaces the whole content of the folder: do not put a document there by hand.
The folder keeps its identifier and its lock. If the compilation or a deposit fails, the folder
keeps its old documents. A project is **touched** if its `thconfig` or a file that it reads
changed since the last commit published. A linked project with an empty folder is published too:
its link is new. `--all` publishes every linked project. `--dry-run` compiles and reports, and
writes nothing.

```sh
thkit therion-update --dry-run
thkit therion-update
```

Both commands take `--repo path` to read another repository. `--therion path` names the Therion
program (default: `therion` in `PATH`), and `--docker-image image` runs the Therion of a Docker
image. In the image of thkit, the default works.

### What happens to each output

| Output | Action |
|---|---|
| `.pdf`, `.svg`, `.png` | deposited, type `topographie` |
| `.kml`, `.kmz` | deposited, type `topographie_kml` |
| `.lox`, `.3d`, `.th`, `.th2`, `.thconfig`, `.tro`, `.trox`, `.xtb` | deposited, type `topo_logiciel` |
| `.xvi`, `.crc` | not deposited, not reported |
| `therion.log` | deposited if it has a warning (see below), else not deposited |
| `.html` | discarded: ngkarst refuses this format |
| a file of more than 25 MB | discarded: a folder takes no more from a service account |
| any other file (`.plt`, `.dxf`, `.csv`, `.txt`, `.zip`…) | deposited, type `autre` |

thkit always sends a type. The types are the ones that the worker of ngkarst gives to the outputs
of a compiled zip, so the reader finds the same documents by both ways. `.plt` and `.dxf` are
`autre`: the type `topo_logiciel` of the API refuses them.

The model that thkit adds is deposited first, as `<folder of the thconfig>.3d`. A file that ngkarst
refuses is discarded and named in the report, with the HTTP status. It is not an error. Two outputs
with one name keep their path in their name, with `_` for `/`.

A project deposits 200 outputs at most, the model included. Each output after the 200th is
discarded with the reason `too many outputs`. The limit never discards the model or the log.

### The log and the warnings

thkit deposits the `therion.log` of the folder of the `thconfig`, with the type `autre`, if the log
has at least one line with the word `warning` (in any case). Without a warning, thkit does not
deposit the log. The log does not count as an output: a pass that deposits only the log fails with
`nothing to deposit`. The report gives the number of warnings of each project.

### The relief of the model

ngkarst lays a model on a relief only if the header of the model names a coordinate system, as
`EPSG:<n>` or `ESRI:<n>`. thkit reads this header after the compilation. If the system is missing,
the report says `relief not applicable`, and `check-pr` warns. This is not an error. To get the
relief, add a `cs` command to the project. thkit does not run TerrainTool and does not deposit a
relief: ngkarst makes it.

### The log

```text
thkit 0.1.0 (1cae70d2), therion 6.4.1
zone-5/47-PDCable/thconfigpdc: published 2 documents, deleted 0 previous, 3 warnings, discarded: `pdc-list.html` (HTML file, not sent: ngkarst refuses it)
  reason: new link, the folder is empty
  folder 2d9e… on the cavity 93ef…
  compiled in 2.4 s: 3 surveys, 12 scraps
  deposited `47-PDCable.3d` (topo_logiciel, 96 KB)
  deposited `pdc-plan.pdf` (topographie, 1.2 MB)
  warning: `pdc-list.html` is not deposited: HTML file, not sent: ngkarst refuses it
zone-2/FLT12/cavite.thconfig: skipped, unchanged since e834284c
zone-2/TDJ/cavite.thconfig: skipped, no link (waiting)
1 projects published, 0 failed, 1 unchanged, 1 without a link, 0 not published
tracking issue #2: last published commit moved to e834284c
```

Each project of the repository has a line, with the reason why thkit compiles it or skips it. If the
folder of an unchanged project is missing, a warning says so: run `thkit link-update --all`. The
surveys and the scraps are the ones that the files of the project define.

### The report and the commit published

`therion-update` writes one comment on the tracking issue, and rewrites it at each pass that works
on a project. For each project it has the line of the log: what it published (with the number of
warnings of Therion), what it discarded, or why it failed, with an extract of the Therion log. The
list of the documents stays in the log. The `Last run` column of the table does not change.

When MetaPost or TeX writes an error (a line that starts with `! `), the extract starts with the
first one, with its context, and says how many errors the log holds:

~~~~text
- `zone-2/FLT12/cavite.thconfig`: compile fails
  ````
  6 MetaPost errors, the first one:
  ! Unknown relation will be considered false.
  <to be read again>
                     :
  <for((0.63,0.75,0,0))> ...)*vs;else:if.prevpos>=0:
  therion: error -- metapost exit code -- 512
  ````
~~~~

The line `therion: error -- metapost exit code -- 512` only says that MetaPost failed. The block
above it says why.

The last commit published moves only if every touched project is published. If one fails, the
other projects are published, the command exits with the code 1, and the next pass tries again.
This commit is its own line in the tracking issue (`Last published commit:`, or `Dernier commit
publié :` in a French issue). `link-update` moves the last commit processed, and the two commands
do not hide their changes from each other.

## `thkit check-pr`

```sh
thkit check-pr --pr 42
```

`check-pr` compiles the projects that the pull request touches, linked or not. The pull request
starts at the common ancestor of `HEAD` and `origin/$GITHUB_BASE_REF` (`origin/main` if the
variable is missing). `--base commit` gives another start. The command fails (exit code 1) in two
cases (`--pr` is required, `--repo`, `--therion` and `--docker-image` work as above):

- a compilation fails;
- a versioned `.xvi` file differs from the file that the compilation writes at the same path. The
  command compares the bytes: two compilations of one project give the same `.xvi`. Compile the
  project again and commit the new file.

The command warns, and does not fail, for a project that has an export and no link: the project has
no cavity, or no row in the tracking issue. The comment also lists the outputs that `therion-update`
would discard, the models whose relief is not applicable, and the link of each project. The comment
is the same one at each push. A pull request that touches no project gets no comment. `--dry-run`
shows the report and writes nothing.

## Workflows for a survey repository

The jobs run in the image of thkit. Fetch the whole history of the repository: the commands read
the commits since the last commit published or processed. Run the passes of `therion-update` and
`link-update` one at a time, from the default branch. Run `link-update` first. The other order is
safe: a project that `link-update` has not settled yet fails (`renamed project without a link`
for a renamed `thconfig`, `no folder for this project` for a new link), the commit published does
not move, and the next pass publishes it.

```mermaid
flowchart TB
    pr["Pull request"] -- "workflow Check" --> check["thkit check-pr"]
    check --> comment["Comment of the pull request"]
    push["Push on the default branch"] -- "workflow Publish" --> update["thkit link-update"]
    update --> publish["thkit therion-update"]
    publish --> folders["Folders of the cavities on ngkarst"]
    weekly["Every Monday"] -- "workflow Links" --> init["thkit link-init<br>thkit link-update --all"]
    init --> issue["Tracking issue<br>links and proposals"]
    update --> issue
    human["Human"] -- "edits the links" --> issue
    issue --> publish
```

```yaml
name: Publish
on:
  push:
    branches: [main]

concurrency:
  group: thkit

jobs:
  publish:
    runs-on: ubuntu-latest
    container:
      image: archive.cds74.org/cds74/thkit:0.1.0
      credentials:
        username: ${{ secrets.REGISTRY_USER }}
        password: ${{ secrets.REGISTRY_TOKEN }}
    env:
      GITEA_TOKEN: ${{ secrets.THKIT_GITEA_TOKEN }}
      NGKARST_TOKEN: ${{ secrets.NGKARST_TOKEN }}
      NGKARST_URL: ${{ vars.NGKARST_URL }}
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - run: thkit link-update
      - run: thkit therion-update
        if: ${{ !cancelled() }}
```

The weekly pass finds the projects that are new or renamed, and proposes their links. It also
repairs a row that failed.

```yaml
name: Links
on:
  schedule:
    - cron: "0 5 * * 1"

concurrency:
  group: thkit

jobs:
  links:
    runs-on: ubuntu-latest
    container:
      image: archive.cds74.org/cds74/thkit:0.1.0
      credentials:
        username: ${{ secrets.REGISTRY_USER }}
        password: ${{ secrets.REGISTRY_TOKEN }}
    env:
      GITEA_TOKEN: ${{ secrets.THKIT_GITEA_TOKEN }}
      NGKARST_TOKEN: ${{ secrets.NGKARST_TOKEN }}
      NGKARST_URL: ${{ vars.NGKARST_URL }}
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - run: thkit link-init
      - run: thkit link-update --all
```

```yaml
name: Check
on:
  pull_request:

jobs:
  check:
    runs-on: ubuntu-latest
    container:
      image: archive.cds74.org/cds74/thkit:0.1.0
      credentials:
        username: ${{ secrets.REGISTRY_USER }}
        password: ${{ secrets.REGISTRY_TOKEN }}
    env:
      GITEA_TOKEN: ${{ secrets.THKIT_GITEA_TOKEN }}
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0
      - run: thkit check-pr --pr ${{ github.event.pull_request.number }}
```

`check-pr` reads the tracking issue and the forge only: it needs no `NGKARST_TOKEN`.

### Images in Git LFS

A repository can keep its heavy images in Git LFS (Large File Storage). `actions/checkout` does
not download these images: each one stays a pointer, a text of a few lines. The workflows above
do not change.

Therion reads images during the compilation: `map-image`, `bitmap` and `-sketch`. Before each
compilation, thkit downloads those that the project reads, with the `git lfs` of the image. It
writes them in its compilation copy only. It does not download the background image of a `.th2`
file: Therion does not read it.

`git lfs` uses the credential that `actions/checkout` keeps in the repository. Do not set
`persist-credentials: false` in these workflows.

If thkit cannot get an image, the compilation of the project fails with this message:

```text
zone-5/img/photo.jpg is a Git LFS pointer, not the file itself: `git lfs smudge` failed: … Install git-lfs, then run `git lfs pull` in the repository
```

Read the cause in the message. If the forge refuses the credential of the job, add `lfs: true` to
`actions/checkout`: the job then downloads all the images of the repository.

Keep the `thconfig`, `.th` and `.th2` files in Git. thkit refuses a Therion file that is a
pointer.
