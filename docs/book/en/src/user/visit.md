# `thkit inspect`, `thkit move`, `thkit rename-survey`

These commands read every Therion project of a repository together. `inspect` changes nothing.
`move` and `rename-survey` rewrite the files of the repository: run them with `--dry-run` first.

```sh
thkit inspect                                  # the repository of the current folder
thkit move data/a.th data/2014/a.th --dry-run   # what the move would write
thkit rename-survey b.part.cave bb             # rename the survey b of part of cave
```

Each command takes `--repo path` to read another repository. The paths that `move`, and the
`thconfig` that `--compare` take, are relative to this repository. The folders that `.thkit.toml`
excludes are left out, as for `thkit status`.

The commands never change a file outside this repository, even a file that a project of the
repository includes (`input ../shared/x`) or a file in a folder that links outside it. They
never change a file that is a symbolic link. In these cases they fail and write nothing. A file
that they rewrite keeps its permissions. If a file changes between the computation and the
write, for example during a comparison, the command fails and writes nothing.

## `thkit inspect`

`thkit inspect` lists:

- each `survey`, `scrap` and `map` that the projects define, with its full name, its file, its
  line and its column;
- each inclusion that a project does not find;
- the orphan files: the `.th` and `.th2` files that no project reads. Backup copies are left out.

The command fails if a project misses an inclusion.

```text
repository: /home/me/survey
projects: 1
objects: 3
  survey cave cave.th:1:8
  survey a.cave data/a.th:1:8
  scrap s1@a.cave data/a.th2:1:7
missing inclusions: 0
orphan files: 1
  old/lost.th
```

## `thkit move`

`thkit move <from> <to>` moves a data file (`.th`, `.th2`), an image or a `.xvi` sketch. It fixes
every path that names the file:

- the `input`, `source` and `import` of every project that reads it;
- the `-sketch`, the image of `xtherion`, `bitmap` and `map-image` of every file that names it;
- the paths in the moved file that Therion reads from its folder: `input`, `-sketch`, the image
  of `xtherion`, `bitmap`, `map-image`.

A new path keeps the form of the old one: relative to the same folder, with `/`, without the
`.th` or `.th2` suffix if the old one had none. A path with a blank is written in quotes, or
in braces on a line of `xtherion`. An absolute path stays absolute: it changes only if it names
the moved file.

The command refuses a move if:

- the file is a configuration file;
- no project reads or names the file;
- the new path is outside the repository, or exists;
- Therion would find another file first under the new name;
- another inclusion would find the moved file before the file that it finds today;
- an inclusion not found today would find the moved file;
- a joined line (`\` at the end of a line) cuts a path to fix.

## `thkit rename-survey`

`thkit rename-survey <survey> <name>` renames a survey. The survey is given by its full name,
innermost first, as Therion writes it: `b.part.cave` is the survey `b` of the survey `part` of
the survey `cave`. The command fixes the definition, the name after `endsurvey`, and each
reference that goes through the survey:

- the stations of `equate`, `fix`, `-entrance`, and of the lines of a `centreline` block;
- the objects of `join`, `select`, `unselect` and of the lines of a `map` block, and the path of
  a survey alone in `select` and `unselect`;
- the `-name` of a point of a scrap, and the value of `-survey`;
- the station that places an image in `xtherion`.

The command refuses a name that is not a Therion identifier, and a name that a neighbour survey
already has. A file that the projects read under several surveys gives the survey one full name
for each, for example a cave read alone and in a network: the command fixes the references to
each of these names.

The command writes each file first to a temporary file next to it. If one of these writes fails,
no file of the repository changes.

## Dry run and comparison

With `--dry-run`, the command lists the files moved and each line rewritten, and writes nothing:

```text
move data/a.th -> data/2014/a.th
cave.th:2
  -   input data/a
  +   input data/2014/a
dry run: nothing written
```

With `--compare <thconfig>`, the command compiles this project with Therion twice, before and
after the change, in two temporary copies of the repository. It compares the shots of the
centreline and the CRC of each output:

| Verdict | Meaning |
|---|---|
| `identical` | same shots, same outputs |
| `same centreline` | same shots; some outputs change, for example the names in a model |
| `different` | the shots change: the command writes nothing and fails |

The comparison fails and writes nothing if the project reads none of the files that the change
touches, if the project gives no shot, if an output of the project is outside the repository,
if a symbolic link of the repository leads out of it, or if the project names a file of the
repository by an absolute path. The Docker container of the comparison runs without network.

Run `--compare` only on a repository that you trust. Therion runs the commands that the project
gives it, for example a `system` command of a layout.

A survey rename gives `same centreline`: the `.lox` model, the SVG and the survey list carry the
names. `--therion <program>` chooses the Therion program; `--docker-image <image>` runs the
Therion of an image, for example the image of thkit. Both options require `--compare`.

```sh
thkit move data/a.th data/2014/a.th --dry-run \
  --compare cave/thconfig --docker-image archive.cds74.org/cds74/thkit:latest
```
