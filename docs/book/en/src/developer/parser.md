# The Therion parser

The crate `thkit-parser` reads a Therion project without loss. The specification is
`docs/specs/spec-parseur.md` (rules `P-nn`, in French); the rules to read a project are those of
`docs/specs/spec-outil-socle.md` (rules `S-nn`).

## The modules

| Module | Role | Rules |
|---|---|---|
| `lex` | tokens of a file, which give it back to the byte | P-01, P-02 |
| `lines` | physical and logical lines, with their bytes | S-01, S-02, P-06 |
| `text` | decoding, command and arguments of a line, classes and ranges of the tokens, as Therion does | S-03 to S-05 |
| `tree` | tree of a file: lines, commands, blocks, positions, bytes, encodings, diagnostics | P-05 to P-19 |
| `typed` | role of the arguments of a typed command and of the typed options | P-12 to P-15 |
| `occurrences` | occurrences of the names and of the paths of a file | P-21 |
| `project` | loading of a project: files, resolved inclusions, contexts, exports, `survey`, occurrences; reading bounded to a root | S-06 to S-18, P-20 to P-26 |
| `repository` | projects of a repository and reverse graph from the files to the projects; scan bounded to its root | S-16 to S-18, P-26 |

The tree keeps the bytes of each line: `SourceFile::write` gives the file back unchanged. The text
of a line, its arguments and its positions follow the reading of Therion.

The visitors (`thkit-visit`) write a file again to the byte. For this, the tree also gives this
information (P-17):

- `Arg::span` and `Command::name_span`: the bytes of an argument or of a command name in the file,
  except when a line join cuts them;
- `Line::encoding` and `Line::encoding_name`: the encoding of the line and its Therion name.

`load_project_cached` gives the resolved inclusions (`Link`) and the context of each data file
(`FileContext`), with or without the trees (P-25).

A server reads the repositories of its users: a path of a project must not lead out of its
repository. Three functions bound the reading to a root (P-26): `read_project_within` for one
project, `scan_repository_within` for a repository, `load_project_cached_within` for the links.

## Add a typed command

A typed command gives the role of the arguments that name an object or a file.

1. Read the syntax of the command in the *Therion Book* 6.4.1 and in the sources of Therion
   (`thbook/ch02.tex`, `thbook/ch03.tex`, `src/therion-core/`).
2. Add a variant to `Typed` (`tree.rs`). It holds the index of each useful argument in
   `Command::args`, not a copy of the text.
3. Add the rule in `type_command` (`typed.rs`). The rule checks the context: kind of the file and
   blocks that hold the command.
4. Give the kind of the occurrences of the command in `command_occurrences` (`occurrences.rs`).
5. Add a case to the test `types_the_commands_that_name_objects_and_files` (`tree.rs`).
6. Add the command to the table of the rule P-13 of the specification.
7. Run `just samples`, then the local campaign on the survey repositories.

A typed option (`-sketch`, `-entrance`, `-survey`) follows the same path with `TypedOption` and
`type_options`.

## The campaigns

`cargo xtask parse-check <repository>` reads each file of the projects of the repository, with the
kind that its role gives it (configuration or data). The task writes each tree again and compares
the bytes. It also checks that the bytes of each argument give its text again
(`SourceFile::span_mismatches`). It lists each diagnostic; with `--strict`, an error diagnostic
makes it fail.

```sh
just samples                                                   # samples of Therion, as the CI
cargo xtask parse-check ~/src/archive.cds74.org/SCASSE/sous-dine
```

If a file changes when the task writes it again, correct the parser before anything else: the
guarantee P-19 has no exception. If an error diagnostic shows, first check the file with Therion
6.4.1: the diagnostic can show a real data error.
