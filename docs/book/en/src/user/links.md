# `thkit link-init` and `thkit link-update`: link each project to a cavity

A **link** ties a Therion project (a `thconfig`) to a cavity of ngkarst. The tracking issue of the
repository holds the links and is the source of truth. On ngkarst, a link shows as a **folder** on
the cavity: it is locked, and it receives the outputs of Therion.

- `thkit link-init` proposes a cavity for each project that has no link.
- `thkit link-update` applies the issue to ngkarst.

Both commands need the environment of the CI: `GITHUB_SERVER_URL`, `GITHUB_REPOSITORY`,
`GITEA_TOKEN`, `NGKARST_TOKEN`, and the address of ngkarst in `NGKARST_URL` or in `.thkit.toml`.

Make `GITEA_TOKEN` the token of a service account of its own, with the scopes `write:issue` and
`read:user`, and give the account write access to the repository. Gitea refuses a secret whose
name starts with `GITEA_`: store the token as `THKIT_GITEA_TOKEN`, and pass it to the job as
`GITEA_TOKEN` (the examples in [Publish](publish.md) do). thkit reads only the tracking issue that
this account wrote. An issue with the same marker from another account is ignored, so nobody else
can steer `link-update`. If a person wrote the issue before, close it: the first run of
`link-init` creates a new one.

An address from `.thkit.toml` is accepted in two cases only: it uses `https` and its host is in
`NGKARST_TRUSTED_HOSTS` (names split by commas, set in the CI and never in the repository), or it
uses `http` on the loopback address. A pull request can change this file, and the token must not
leave for another host.

Run each command with `--dry-run` first. It reads, decides and reports. It writes nothing in the
issue and nothing on ngkarst.

```sh
thkit link-init --dry-run
thkit link-init
thkit link-update --dry-run
thkit link-update
```

`link-init` takes `--language fr|en` to choose the language of the tracking issue that it opens.
The default is the key `language` of the section `[tracking]` of `.thkit.toml`, else French. See
[Status](status.md) for the details.

The commands take `--repo path` to read another repository. To read the entrances of a project,
they run Therion: `--therion path` names the program, and `--docker-image image` runs the Therion
of a Docker image.

## How `link-init` chooses

`link-init` looks at each project that has an active export and no link. It uses three clues:

1. the name of the folder of the `thconfig` (its parent folder if the first name tells nothing);
2. the names of the output files of the exports;
3. the entrances of the project, which Therion exports in WGS 84, against the entrances of ngkarst
   within 100 m.

A project without a coordinate system (no `cs` and no `fix`) gives no entrance: Therion cannot
export a position. `link-init` says `no entrance: the project is not georeferenced` and decides
with the two other clues. This is not a failure of Therion.

A name agrees with a cavity if their words are the same, without case, accents or separators, and
without generic words such as `thconfig`, `topo`, `plan` or `gouffre`. A word that mixes letters
and digits (`P9`, `A2`) is a code of cavity: two different codes never agree.

- **One cavity that stands clear of the others:** `link-init` writes the link in the issue and
  creates the folder. The cavity needs two kinds of clues at least, one of them a word of name or
  an entrance. A code such as `A2` alone is not enough: the same code seen twice is not two
  clues. Each other candidate must have one kind of clue only, and two kinds less than the
  cavity. A neighbour that only has an entrance within 100 m does not stop the link: the cavity
  with its folder name, its export name and its entrance does.
- **Any other case:** `link-init` writes its candidates in the issue, with the clues of each, and
  waits for a human. It creates no folder.

### Declare the cavity in the `thconfig`

A comment line of the `thconfig` can name its cavity by its uuid in ngkarst. Underock writes this
line at the top of the `thconfig` of a new survey:

```text
# ngkarst: cavite 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09
```

This declaration comes before the three clues:

| The `thconfig` declares | `link-init` and `link-update` |
|---|---|
| a cavity of ngkarst | write the link and create the folder, without reading the entrances or running Therion |
| a uuid that ngkarst does not know | write no link; the log says `the declared cavity … is not in ngkarst` |
| two different cavities or more | write no link; the log says `the thconfig declares … cavities` |

Without a link, the declared cavities come first in the proposals. A declaration never replaces
your choice: a row that has a cavity or a ticked `Do not publish` box stays as it is. The line
must have exactly this form; only the case of the words and the spaces can change. Any other
comment line declares nothing.

## Correct a link

Edit the tracking issue in the forge. `link-update` reads your edits at its next run.

- **Set a cavity:** write the uuid, or the address of the cavity, in the `Cavity` column.
- **Change a cavity:** replace the value. `link-update` moves the folder with its content.
- **Do not publish a project:** tick the `Do not publish` box. `link-update` deletes the folder.
  If you untick the box and write no cavity, only `link-init` decides this row again.
- **Remove a row:** `link-update` deletes the folder of this project, then decides again as for a
  new project.

Do not edit the `Last run` column: thkit writes it and uses it to see what you changed.

## What `link-update` does

| What it finds | What it does |
|---|---|
| A linked row without a folder | creates the locked folder on the cavity |
| A cavity different from the cavity of the folder | moves the folder |
| A row removed, or `Do not publish` ticked | deletes the folder |
| A `thconfig` renamed or moved in Git | follows the file: the folder keeps its content, the row its link |
| A `thconfig` deleted from Git | deletes the folder, the row says `absent` |
| A cavity that ngkarst does not know | does nothing, the row says `cavity not found` and counts as an error |
| The `Cavity` cell of a linked row cleared | deletes the folder, then decides as for a new project |
| A `thconfig` still in the repository that is no project any more | keeps the folder, the row says `not a project` |
| A new `thconfig` | decides as `link-init` does |

### Read the log

```text
thkit 0.1.0 (1cae70d2)
zone-5/A1/thconfig: created the folder `A1/thconfig` (2d9e…) on the cavity GSF3 (02e7…)
zone-5/A1/thconfig: warning: no clue supports the link to GSF3 (02e7…): the names of the directory and of the exports do not agree with it, the project declares no entrance; check the cavity in the tracking issue
zone-2/TDJ/cavite.thconfig: waiting for a human, 5 proposals in the tracking issue
zone-2/SD27/gen-xvi.thconfig: Therion failed at the last decision, 1 proposals in the tracking issue
26 projects: 17 linked, 0 not published, 4 waiting for a human, 2 no candidate, 1 no export, 2 Therion fails, 0 in error
tracking issue #2: updated
```

The log names each action once it is done, and each project that has no link, with the reason. Each
project is in one count only. `Therion fails` is not an error: the project does not compile, so
`link-init` cannot read its entrances and never links it alone.

`link-update` checks a link when you write it or change it. The warning `no clue supports the link`
says that the declaration, the folder name, the export names and the entrances do not point to the
cavity. It stops nothing, and the link may be right: check that you copied the right cavity. thkit
says it once.

`link-update` checks the rows that changed, and the files that Git changed since the last commit
processed. `--all` checks every row, and still reads the renames from Git. A second run without a
change writes nothing. The CI must fetch the whole history of the repository: with a shallow clone
that lacks the last commit processed, `link-init` and `link-update` stop and ask for it.

Run the commands from the default branch only, and run one pass at a time: two passes at once
create two folders for one project, and a commit that a branch of a pull request wrote in the issue
may not be an ancestor of the default branch after a squash.

`link-init` does not repair a row that a first run left in error: `link-update` does, and
`link-init` reports the row as it is.

If a row ends in an error, the other rows still run, the command exits with the code 1, and the
last commit processed does not move: the next run checks again.

Never rename a folder or change its lock on ngkarst: thkit finds the folders by their external
reference, which has the form `owner/repository#path/to/thconfig`, not by their title.
