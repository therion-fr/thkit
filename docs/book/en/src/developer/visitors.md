# The visitors of the tree

The crate `thkit-visit` walks the projects of a repository, changes their files and compares the
outputs of Therion before and after. The specification is `docs/specs/spec-visiteurs.md` (rules
`V-nn`, in French); ADR-0003 explains why this code lives outside the parser.

## The modules

| Module | Role | Rules |
|---|---|---|
| `corpus` | projects loaded together, list of the files, resolved inclusions, contexts; loading bounded to the root | V-01, V-02 |
| `visit` | trait `Visitor`, walk by file and by tree of the `survey` | V-03 to V-05 |
| `edit` | edits, batch, overlaps, dry run, write | V-06 to V-13 |
| `references` | paths that the corpus names, with their line and their target | V-28 |
| `relocate` | move or rename a file, an image or a sketch | V-14 to V-17 |
| `rename` | rename a `survey` | V-18 to V-20 |
| `comparator` | Therion before and after a batch | V-21 to V-24 |
| `inventory`, `check` | the two sample visitors of `thkit inspect` | V-25 to V-27 |

The corpus keeps no tree. A walk parses each file when it visits it, then frees it. On
`chantier-bd-topo` (14,832 files, 434 MB), to keep the trees cost 6.4 GB; without them,
`thkit inspect` uses 1.6 GB.

## Write a visitor

A visitor implements the trait `Visitor`. Each method has an empty body by default: write only
the methods that you need.

1. Choose the walk: `walk_files` (file by file, in the order of first reading) or `walk_surveys`
   (tree of the `survey` of each project).
2. Read the context of a node in `Context`: the file, the blocks that hold it and the `survey`
   that hold it, from the farthest to the nearest.
3. Read the role of the arguments in `Command::typed` and `Command::options`, not in the raw text:
   the rule P-13 of the parser sets these roles.
4. To change a file, add edits to a `Batch`: `replace_arg` replaces an argument and adds the quotes
   that Therion expects. Never write during the walk.
5. Call `Batch::plan`, then `Plan::report` for the dry run, or `Plan::write`.

```rust
use thkit_parser::tree::{Command, Typed};
use thkit_visit::{Context, Corpus, Visitor, walk_files};

/// Counts the `equate` commands of each file.
#[derive(Default)]
struct Equates(usize);

impl Visitor for Equates {
    fn command(&mut self, command: &Command, _: &Context<'_>) {
        if matches!(command.typed, Typed::Equate { .. }) {
            self.0 += 1;
        }
    }
}

fn count(corpus: &Corpus) -> Result<usize, thkit_visit::CorpusError> {
    let mut equates = Equates::default();
    walk_files(corpus, &mut equates)?;
    Ok(equates.0)
}
```

The rustdoc of the crate holds the same example: the doctests compile it.

The commands that open and close a block also go through `command`, with the context outside the
block. One exception: Therion reads the options of `survey` in the `survey` itself.

## The edits

An edit replaces a range of bytes of a file. The parser gives the range of each command and of
each argument (`Command::name_span`, `Arg::span`), except when a line join cuts them: the edit is
then refused. The new text is encoded with the encoding of its line. Two edits that overlap make
the whole batch refused, with a message that names both.

## The references

`references` lists each path that the files of the corpus name: inclusions, images and sketches.
An editor uses it to show the lines that name a file, and the paths that lead nowhere.

1. Load the corpus with `Corpus::from_repository_within`: it reads no file outside the repository.
2. To find the lines that name a file, keep the references with this `target`.
3. To find the paths without a file, keep the references whose `present` is false.
4. To show the lines corrected before a move, call `move_file`, then `Batch::plan`. Nothing is
   written.

```rust
use std::path::Path;
use thkit_visit::{Corpus, Plan, Reference, TransformError, move_file, references};

/// The lines that name `file`, an absolute path, and the paths without a file.
fn usages(corpus: &Corpus, file: &Path) -> Result<[Vec<Reference>; 2], thkit_visit::CorpusError> {
    let all = references(corpus)?;
    let naming = all
        .iter()
        .filter(|one| one.target == file)
        .cloned()
        .collect();
    let absent = all.into_iter().filter(|one| !one.present).collect();
    Ok([naming, absent])
}

/// The lines that a move would rewrite: `PlannedFile::lines` of each file of the plan.
fn preview(corpus: &Corpus, from: &Path, to: &Path) -> Result<Plan, TransformError> {
    Ok(move_file(corpus, from, to)?.plan(corpus)?)
}
```

The line and the text of a `Reference` are those of the `ChangedLine` of the plan: the two lists
join on the file and the line. The plan also holds the lines of the moved file whose own paths
change. A server that writes the files itself takes `PlannedFile::bytes`.

## The local trials of the comparator

The tests of `crates/thkit-visit/tests/therion.rs` run Therion: they are ignored by default. To
run them:

1. Build the image: `just image`. It holds Therion 6.4.1 with the tag `thkit:local`.
2. Download the samples of Therion: `just samples`.
3. Run the tests on the samples (first command below).
4. For the trials on the SCASSE clones, give the folder of the clones in `THKIT_SCASSE` (second
   command).

```sh
cargo nextest run -p thkit-visit --run-ignored only -E 'test(/keeps/)'
THKIT_SCASSE=~/src/archive.cds74.org/SCASSE cargo nextest run -p thkit-visit --run-ignored only
```

`THKIT_THERION` chooses another Therion: `docker:<image>` or the path of a program.

| Trial | Batch | Shots | Verdict |
|---|---|---|---|
| sample `basics` | move `rabbit.th2` two levels | 15 | `identical` |
| sample `basics` | rename `rabbit` | 15 | `same centreline` |
| sous-dine, FLT19 | move a `.th` and a `.th2` | 1,584 | `identical` |
| sous-dine, FLT19 | rename `topo19800629.FLT19` | 1,584 | `same centreline` |
| bertrand, Tanne à Paccot | move a `.th` to a folder with a blank | 2,922 | `identical` |
| bertrand, Tanne à Paccot | rename `artisanat.paccot` | 2,922 | `same centreline` |

A rename gives `same centreline`: the `.lox` model, the SVG, the XHTML and the list of the
`survey` hold the names. The PDF files and the KML do not change.
