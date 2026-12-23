//! Edits of the files of a corpus: the model, the grouped application, the dry run (rules V-06 to
//! V-13 of `docs/specs/spec-visiteurs.md`).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ops::Range;
use std::path::{Path, PathBuf};

use encoding_rs::{Encoding, UTF_8};
use thkit_parser::text::therion_writes;
use thkit_parser::tree::{Arg, Node, SourceFile};

use crate::corpus::{Corpus, CorpusError};

/// The replacement of a range of bytes of a file by a text: an insertion if the range is empty, a
/// deletion if the text is empty (rule V-06).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// The file.
    pub file: PathBuf,
    /// The bytes replaced.
    pub span: Range<usize>,
    /// The new text, before its encoding.
    pub text: String,
}

/// The move of a file to a new path; the edits of the file apply to its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    /// The path of the file in the corpus.
    pub from: PathBuf,
    /// Its new path.
    pub to: PathBuf,
    /// `true` for a file that the corpus names but does not parse, such as an image: it moves with
    /// its bytes unchanged. `false` for a configuration or data file of the corpus.
    pub named: bool,
}

/// Error of an edit or of a batch.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    /// Two edits overlap (rule V-10).
    #[error("overlapping edits in {file}: {first} and {second}")]
    Overlap {
        /// The file.
        file: String,
        /// The first edit: place, old and new text.
        first: String,
        /// The second edit.
        second: String,
    },
    /// The encoding of the line cannot write the new text (rule V-07).
    #[error("{place}: the encoding {encoding} cannot write `{text}`")]
    Encoding {
        /// The place of the edit.
        place: String,
        /// The encoding.
        encoding: &'static str,
        /// The text.
        text: String,
    },
    /// An argument cut by a joined line cannot be replaced in place.
    #[error("{place}: the argument `{text}` is cut by a joined line")]
    Cut {
        /// The place of the argument.
        place: String,
        /// The argument.
        text: String,
    },
    /// An edit or a move names a file outside the corpus.
    #[error("{0} is not a file of the corpus")]
    Unknown(String),
    /// A file of the corpus cannot be read.
    #[error("{0}")]
    Read(String),
    /// A range lies outside its file.
    #[error("{file}: the bytes {start}..{end} lie outside the file")]
    Range {
        /// The file.
        file: String,
        /// Start of the range.
        start: usize,
        /// End of the range.
        end: usize,
    },
    /// A file to change lies outside the root of the corpus (rule V-11).
    #[error("{0} lies outside the repository: thkit does not change it")]
    Outside(String),
    /// A file to change is a symbolic link: replacing it would cut the link (rule V-11).
    #[error("{0} is a symbolic link: thkit does not change it")]
    Link(String),
    /// The new text holds U+FFFD: it comes from bytes that the encoding of the line cannot read,
    /// and writing it would lose them (rule V-07).
    #[error(
        "{place}: the line holds bytes that its encoding cannot read; `{text}` is not rewritten"
    )]
    Unreadable {
        /// The place of the edit.
        place: String,
        /// The new text.
        text: String,
    },
    /// A move is refused (rule V-11).
    #[error("cannot move {from} to {to}: {reason}")]
    Move {
        /// The file.
        from: String,
        /// The new path.
        to: String,
        /// Why.
        reason: String,
    },
}

/// Edits and moves applied together, after the traversals that produce them (rule V-09).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    /// The edits.
    pub edits: Vec<Edit>,
    /// The moves.
    pub moves: Vec<Move>,
}

impl Batch {
    /// Replaces a range of bytes of a file.
    pub fn replace(&mut self, file: &Path, span: Range<usize>, text: impl Into<String>) {
        self.edits.push(Edit {
            file: file.to_path_buf(),
            span,
            text: text.into(),
        });
    }

    /// Inserts a text before a byte of a file.
    pub fn insert(&mut self, file: &Path, at: usize, text: impl Into<String>) {
        self.replace(file, at..at, text);
    }

    /// Deletes a range of bytes of a file.
    pub fn delete(&mut self, file: &Path, span: Range<usize>) {
        self.replace(file, span, String::new());
    }

    /// Replaces an argument by a new value, quoted as Therion reads it (rule V-08).
    ///
    /// # Errors
    ///
    /// [`EditError::Cut`] if a joined line cuts the argument.
    pub fn replace_arg(&mut self, file: &Path, arg: &Arg, value: &str) -> Result<(), EditError> {
        let Some(span) = arg.span.clone() else {
            return Err(EditError::Cut {
                place: format!(
                    "{}:{}:{}",
                    file.display(),
                    arg.position.line,
                    arg.position.column
                ),
                text: arg.text.clone(),
            });
        };
        self.replace(file, span, quote(value));
        Ok(())
    }

    /// Moves a file of the corpus.
    pub fn move_file(&mut self, from: &Path, to: &Path) {
        self.moves.push(Move {
            from: from.to_path_buf(),
            to: to.to_path_buf(),
            named: false,
        });
    }

    /// Moves a file that the corpus names but does not parse: an image, a sketch, an import.
    pub fn move_named_file(&mut self, from: &Path, to: &Path) {
        self.moves.push(Move {
            from: from.to_path_buf(),
            to: to.to_path_buf(),
            named: true,
        });
    }

    /// Adds the edits and moves of another batch.
    pub fn extend(&mut self, other: Batch) {
        self.edits.extend(other.edits);
        self.moves.extend(other.moves);
    }

    /// `true` if the batch changes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.edits.is_empty() && self.moves.is_empty()
    }

    /// Computes the new bytes of each file, without writing anything (rule V-12).
    ///
    /// # Errors
    ///
    /// An [`EditError`] if two edits overlap, if an encoding cannot write a text, or if a move is
    /// refused.
    pub fn plan(&self, corpus: &Corpus) -> Result<Plan, EditError> {
        let moves = self.checked_moves(corpus)?;
        let mut by_file: BTreeMap<&Path, Vec<&Edit>> = BTreeMap::new();
        for edit in &self.edits {
            by_file.entry(&edit.file).or_default().push(edit);
        }
        for path in moves.keys() {
            by_file.entry(path).or_default();
        }
        let mut files = Vec::new();
        for (path, mut edits) in by_file {
            if corpus.file(path).is_none()
                && edits.is_empty()
                && let Some(to) = moves.get(path)
            {
                files.push(plan_named(corpus, path, to)?);
                continue;
            }
            let file = corpus.tree(path).map_err(|error| match error {
                CorpusError::Unknown(path) => EditError::Unknown(path),
                other => EditError::Read(other.to_string()),
            })?;
            edits.sort_by(|a, b| {
                (a.span.start, a.span.end, &a.text).cmp(&(b.span.start, b.span.end, &b.text))
            });
            edits.dedup();
            let shown = corpus.shown(path);
            let encodings = line_encodings(&file);
            let mut resolved = Vec::new();
            for edit in &edits {
                if edit.span.start > edit.span.end || edit.span.end > file.bytes.len() {
                    return Err(EditError::Range {
                        file: shown,
                        start: edit.span.start,
                        end: edit.span.end,
                    });
                }
                let (encoding, name) = encoding_at(&encodings, edit.span.start);
                if edit.text.contains(char::REPLACEMENT_CHARACTER) {
                    return Err(EditError::Unreadable {
                        place: place(&shown, &file.bytes, edit.span.start, encoding),
                        text: edit.text.clone(),
                    });
                }
                let (bytes, _, unmappable) = encoding.encode(&edit.text);
                if unmappable || !therion_writes(name, &edit.text) {
                    return Err(EditError::Encoding {
                        place: place(&shown, &file.bytes, edit.span.start, encoding),
                        encoding: name,
                        text: edit.text.clone(),
                    });
                }
                resolved.push(Resolved {
                    span: edit.span.clone(),
                    bytes: bytes.into_owned(),
                    encoding,
                });
            }
            check_overlaps(&shown, &file.bytes, &resolved)?;
            let bytes = splice(&file.bytes, &resolved);
            let lines = changed_lines(&file.bytes, &resolved);
            let to = moves
                .get(path)
                .cloned()
                .unwrap_or_else(|| path.to_path_buf());
            if bytes != file.bytes || to != path {
                check_place(corpus, path, &to)?;
                files.push(PlannedFile {
                    from: path.to_path_buf(),
                    to,
                    bytes,
                    lines,
                    checksum: checksum(&file.bytes),
                });
            }
        }
        Ok(Plan {
            root: corpus.root.clone(),
            files,
        })
    }

    fn checked_moves(&self, corpus: &Corpus) -> Result<BTreeMap<&Path, PathBuf>, EditError> {
        let mut moves: BTreeMap<&Path, PathBuf> = BTreeMap::new();
        for step in &self.moves {
            let refuse = |reason: &str| EditError::Move {
                from: corpus.shown(&step.from),
                to: corpus.shown(&step.to),
                reason: reason.to_owned(),
            };
            if corpus.file(&step.from).is_none() && !step.named {
                return Err(refuse("the file is not in the corpus"));
            }
            if step.to.exists() {
                return Err(refuse("the new path exists"));
            }
            if moves.values().any(|to| *to == step.to) {
                return Err(refuse("another file moves to the same path"));
            }
            if moves.insert(&step.from, step.to.clone()).is_some() {
                return Err(refuse("the file moves twice"));
            }
        }
        Ok(moves)
    }
}

/// Refuses to change `path` or to move it to `to` if one of them leads outside the root, or if
/// `path` is a symbolic link (rule V-11).
fn check_place(corpus: &Corpus, path: &Path, to: &Path) -> Result<(), EditError> {
    if !resolves_under(&corpus.root, path) || !resolves_under(&corpus.root, to) {
        return Err(EditError::Outside(corpus.shown(path)));
    }
    if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(EditError::Link(corpus.shown(path)));
    }
    Ok(())
}

/// The move of a file that the corpus does not parse: its bytes do not change. Its place is
/// checked before it is read.
fn plan_named(corpus: &Corpus, from: &Path, to: &Path) -> Result<PlannedFile, EditError> {
    check_place(corpus, from, to)?;
    if !from.is_file() {
        return Err(EditError::Move {
            from: corpus.shown(from),
            to: corpus.shown(to),
            reason: "the file does not exist".to_owned(),
        });
    }
    let bytes = std::fs::read(from)
        .map_err(|error| EditError::Read(format!("cannot read {}: {error}", corpus.shown(from))))?;
    Ok(PlannedFile {
        from: from.to_path_buf(),
        to: to.to_path_buf(),
        checksum: checksum(&bytes),
        bytes,
        lines: Vec::new(),
    })
}

/// The quoted form of an argument (rule V-08).
#[must_use]
pub fn quote(value: &str) -> String {
    let plain = !value.is_empty()
        && !value.starts_with('#')
        && !value.starts_with('[')
        && !value.contains(|c: char| c.is_whitespace() || c == '"');
    if plain {
        value.to_owned()
    } else {
        format!("\"{}\"", value.replace('"', "\"\""))
    }
}

/// The result of a batch: the new bytes of each file changed or moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The root of the corpus.
    pub root: PathBuf,
    /// The files, sorted by their path in the corpus.
    pub files: Vec<PlannedFile>,
}

/// A file that a plan writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedFile {
    /// Its path in the corpus.
    pub from: PathBuf,
    /// Its new path: `from` if it does not move.
    pub to: PathBuf,
    /// Its new bytes.
    pub bytes: Vec<u8>,
    /// The lines rewritten.
    pub lines: Vec<ChangedLine>,
    /// A checksum of the bytes that the plan read: the write checks that the file still holds
    /// them.
    pub checksum: u64,
}

/// A checksum of bytes, the same from one run to the next.
fn checksum(bytes: &[u8]) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    std::hash::Hasher::write(&mut hasher, bytes);
    std::hash::Hasher::finish(&hasher)
}

/// A line rewritten, or several lines when one edit spans them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedLine {
    /// The number of the first line.
    pub line: usize,
    /// The old text, without its line end.
    pub old: String,
    /// The new text, without its line end.
    pub new: String,
}

impl Plan {
    /// The dry run: each move, then each line rewritten (rule V-12).
    #[must_use]
    pub fn report(&self) -> String {
        let mut out = String::new();
        let shown = |path: &Path| {
            path.strip_prefix(&self.root)
                .unwrap_or(path)
                .display()
                .to_string()
        };
        for file in &self.files {
            if file.to != file.from {
                let _ = writeln!(out, "move {} -> {}", shown(&file.from), shown(&file.to));
            }
        }
        for file in &self.files {
            for line in &file.lines {
                let _ = writeln!(out, "{}:{}", shown(&file.from), line.line);
                let _ = writeln!(out, "  - {}", line.old);
                let _ = writeln!(out, "  + {}", line.new);
            }
        }
        out
    }

    /// Writes the plan in the corpus: each file at its new path, then removes the old path of each
    /// file moved (rule V-13).
    ///
    /// # Errors
    ///
    /// The first error of the file system.
    pub fn write(&self) -> std::io::Result<()> {
        self.write_under(&self.root)
    }

    /// The path in the copy whose root is `root` of a path of the corpus.
    fn place(&self, root: &Path, path: &Path) -> PathBuf {
        match path.strip_prefix(&self.root) {
            Ok(relative) => root.join(relative),
            Err(_) => path.to_path_buf(),
        }
    }

    /// Refuses a write outside the copy, a file changed since the plan, and a new path taken.
    fn check_before_write(&self, root: &Path) -> std::io::Result<()> {
        let place = |path: &Path| self.place(root, path);
        // A copy holds only the files under the root: never write outside it.
        if root != self.root
            && let Some(file) = self
                .files
                .iter()
                .find(|file| !file.from.starts_with(&self.root) || !file.to.starts_with(&self.root))
        {
            return Err(std::io::Error::other(format!(
                "{} lies outside the root {}: the copy cannot hold it",
                file.to.display(),
                self.root.display()
            )));
        }
        for file in &self.files {
            let from = place(&file.from);
            let now = std::fs::read(&from)?;
            if checksum(&now) != file.checksum {
                return Err(std::io::Error::other(format!(
                    "{} changed since the plan: nothing written",
                    from.display()
                )));
            }
            let to = place(&file.to);
            if file.to != file.from && std::fs::symlink_metadata(&to).is_ok() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!("{} exists since the plan: nothing written", to.display()),
                ));
            }
        }
        Ok(())
    }

    /// Writes the plan in a copy of the corpus whose root is `root`. First, it checks that each
    /// file still holds the bytes that the plan read, and that each new path of a move is free.
    /// Each file is then written to a temporary file next to its new path; if one of these
    /// writes fails, the temporary files and the folders created are removed, and no file of the
    /// corpus changes. Then each temporary file replaces its file, and the old paths of the
    /// files moved are removed.
    ///
    /// # Errors
    ///
    /// The first error of the file system.
    pub fn write_under(&self, root: &Path) -> std::io::Result<()> {
        let place = |path: &Path| self.place(root, path);
        self.check_before_write(root)?;
        let mut written: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut folders: Vec<PathBuf> = Vec::new();
        let undo = |written: &[(PathBuf, PathBuf)], folders: &[PathBuf]| {
            for (temporary, _) in written {
                let _ = std::fs::remove_file(temporary);
            }
            // The deepest folders first: `remove_dir` removes only an empty folder.
            for folder in folders.iter().rev() {
                let _ = std::fs::remove_dir(folder);
            }
        };
        for file in &self.files {
            let to = place(&file.to);
            let mut name = to.file_name().unwrap_or_default().to_os_string();
            name.push(".thkit-tmp");
            let temporary = to.with_file_name(name);
            if let Some(parent) = to.parent() {
                let missing: Vec<PathBuf> = parent
                    .ancestors()
                    .take_while(|folder| !folder.exists())
                    .map(Path::to_path_buf)
                    .collect();
                if let Err(error) = std::fs::create_dir_all(parent) {
                    undo(&written, &folders);
                    return Err(error);
                }
                folders.extend(missing.into_iter().rev());
            }
            // `create_new` fails if the path exists, and never follows a link placed there.
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            // The temporary file never holds wider permissions than the file that it replaces.
            #[cfg(unix)]
            {
                use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
                let mode = std::fs::metadata(place(&file.from))
                    .map_or(0o600, |meta| meta.permissions().mode() & 0o777);
                options.mode(mode);
            }
            let result = options
                .open(&temporary)
                .map_err(|error| {
                    let message = format!("{}: {error}", temporary.display());
                    (std::io::Error::new(error.kind(), message), false)
                })
                .and_then(|mut out| {
                    let fill = |out: &mut std::fs::File| -> std::io::Result<()> {
                        std::io::Write::write_all(out, &file.bytes)?;
                        // The new file keeps the permissions of the file that it replaces.
                        match std::fs::metadata(place(&file.from)) {
                            Ok(meta) => out.set_permissions(meta.permissions()),
                            Err(_) => Ok(()),
                        }
                    };
                    fill(&mut out).map_err(|error| (error, true))
                });
            if let Err((error, created)) = result {
                if created {
                    let _ = std::fs::remove_file(&temporary);
                }
                undo(&written, &folders);
                return Err(error);
            }
            written.push((temporary, to));
        }
        let mut replaced: Vec<&Path> = Vec::new();
        for (index, (temporary, to)) in written.iter().enumerate() {
            let moved = self
                .files
                .iter()
                .any(|file| file.to != file.from && self.place(root, &file.to) == *to);
            if let Err(error) = replace(temporary, to, moved) {
                for (temporary, _) in &written[index..] {
                    let _ = std::fs::remove_file(temporary);
                }
                return Err(partial(&error, &replaced));
            }
            replaced.push(to);
        }
        for file in &self.files {
            if file.to != file.from
                && let Err(error) = std::fs::remove_file(place(&file.from))
            {
                return Err(partial(&error, &replaced));
            }
        }
        Ok(())
    }
}

struct Resolved {
    span: Range<usize>,
    bytes: Vec<u8>,
    encoding: &'static Encoding,
}

/// `true` if `path` stays under `root` once the links of both are resolved. The part of `path`
/// that does not exist yet adds names, without links: it stays where its parent is.
pub(crate) fn resolves_under(root: &Path, path: &Path) -> bool {
    if !path.starts_with(root) {
        return false;
    }
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    for ancestor in path.ancestors() {
        if let Ok(resolved) = ancestor.canonicalize() {
            let rest = path.strip_prefix(ancestor).unwrap_or(Path::new(""));
            return resolved.join(rest).starts_with(&root);
        }
    }
    false
}

/// The encoding of a line: its decoder and its Therion name.
struct LineEncoding {
    span: Range<usize>,
    encoding: &'static Encoding,
    name: &'static str,
}

/// The span and the encoding of every line of a file, in the order of the file.
fn line_encodings(file: &SourceFile) -> Vec<LineEncoding> {
    fn push(line: &thkit_parser::tree::Line, out: &mut Vec<LineEncoding>) {
        out.push(LineEncoding {
            span: line.span.clone(),
            encoding: line.encoding,
            name: line.encoding_name,
        });
    }
    fn collect(nodes: &[Node], out: &mut Vec<LineEncoding>) {
        for node in nodes {
            match node {
                Node::Line(line) => push(&line.line, out),
                Node::Command(command) => push(&command.line, out),
                Node::Block(block) => {
                    push(&block.open.line, out);
                    collect(&block.nodes, out);
                    if let Some(close) = &block.close {
                        push(&close.line, out);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    collect(&file.nodes, &mut out);
    out
}

/// The encoding of the line that holds `offset`, and its Therion name; the lines are in the
/// order of the file.
fn encoding_at(lines: &[LineEncoding], offset: usize) -> (&'static Encoding, &'static str) {
    let index = lines.partition_point(|line| line.span.end <= offset);
    lines
        .get(index)
        .filter(|line| line.span.contains(&offset))
        .or_else(|| lines.last())
        .map_or((UTF_8, "utf-8"), |line| (line.encoding, line.name))
}

/// `line:column` of a byte, the column in characters of its encoding.
fn place(file: &str, bytes: &[u8], offset: usize, encoding: &'static Encoding) -> String {
    let start = line_start(bytes, offset);
    let line = line_number(bytes, start);
    let (prefix, _) = encoding.decode_without_bom_handling(&bytes[start..offset]);
    format!("{file}:{line}:{}", prefix.chars().count() + 1)
}

/// The number of the line of a byte, from 1.
fn line_number(bytes: &[u8], offset: usize) -> usize {
    bytes[..offset].split(|&byte| byte == b'\n').count()
}

fn line_start(bytes: &[u8], offset: usize) -> usize {
    bytes[..offset]
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(0, |index| index + 1)
}

pub(crate) fn line_end(bytes: &[u8], offset: usize) -> usize {
    bytes[offset..]
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(bytes.len(), |index| offset + index)
}

/// The text of a line, without its line end.
pub(crate) fn line_text(line: &[u8], encoding: &'static Encoding) -> String {
    let (text, _) = encoding.decode_without_bom_handling(line);
    text.trim_end_matches(['\r', '\n']).to_owned()
}

/// Puts the temporary file at `to`. The new path of a move must stay free: a hard link fails if
/// a file appeared there since the check, where `rename` would replace it.
fn replace(temporary: &Path, to: &Path, moved: bool) -> std::io::Result<()> {
    if moved {
        match std::fs::hard_link(temporary, to) {
            Ok(()) => return std::fs::remove_file(temporary),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(std::io::Error::new(
                    error.kind(),
                    format!("{} exists since the plan", to.display()),
                ));
            }
            // A file system without hard links: `rename`, after the check.
            Err(_) => {}
        }
    }
    std::fs::rename(temporary, to)
}

/// The error of a write that stops after some files are replaced: the batch is then partly
/// applied, and the message says which files changed.
fn partial(error: &std::io::Error, replaced: &[&Path]) -> std::io::Error {
    if replaced.is_empty() {
        return std::io::Error::new(error.kind(), error.to_string());
    }
    let list: Vec<String> = replaced
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    std::io::Error::new(
        error.kind(),
        format!(
            "{error}; the batch is partly written, these files changed: {}",
            list.join(", ")
        ),
    )
}

/// Refuses two edits that overlap (rule V-10), in one pass over the edits sorted by start, then
/// end: `reach` is the edit with content that ends last so far, `insertion` the last insertion.
fn check_overlaps(file: &str, bytes: &[u8], edits: &[Resolved]) -> Result<(), EditError> {
    let mut reach: Option<&Resolved> = None;
    let mut insertion: Option<&Resolved> = None;
    for b in edits {
        let at = b.span.start;
        let clash = if b.span.is_empty() {
            reach
                .filter(|a| a.span.start < at && at < a.span.end)
                .or(insertion.filter(|a| a.span.start == at))
        } else {
            reach.filter(|a| at < a.span.end)
        };
        if b.span.is_empty() {
            insertion = Some(b);
        } else if reach.is_none_or(|a| b.span.end > a.span.end) {
            reach = Some(b);
        }
        if let Some(a) = clash {
            let describe = |edit: &Resolved| {
                let (old, _) = edit
                    .encoding
                    .decode_without_bom_handling(&bytes[edit.span.clone()]);
                let (new, _) = edit.encoding.decode_without_bom_handling(&edit.bytes);
                format!(
                    "{} `{old}` -> `{new}`",
                    place(file, bytes, edit.span.start, edit.encoding)
                )
            };
            return Err(EditError::Overlap {
                file: file.to_owned(),
                first: describe(a),
                second: describe(b),
            });
        }
    }
    Ok(())
}

/// The bytes with the edits applied; the edits are sorted and do not overlap.
fn splice(bytes: &[u8], edits: &[Resolved]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    for edit in edits {
        out.extend_from_slice(&bytes[at..edit.span.start]);
        out.extend_from_slice(&edit.bytes);
        at = edit.span.end;
    }
    out.extend_from_slice(&bytes[at..]);
    out
}

/// The lines that the edits touch, before and after, merged when they share a line.
fn changed_lines(bytes: &[u8], edits: &[Resolved]) -> Vec<ChangedLine> {
    let mut groups: Vec<(Range<usize>, Vec<&Resolved>)> = Vec::new();
    for edit in edits {
        let lines = line_start(bytes, edit.span.start)..line_end(bytes, edit.span.end);
        match groups.last_mut() {
            Some((range, members)) if lines.start <= range.end => {
                range.end = range.end.max(lines.end);
                members.push(edit);
            }
            _ => groups.push((lines, vec![edit])),
        }
    }
    groups
        .into_iter()
        .filter_map(|(range, members)| {
            let encoding = members.first()?.encoding;
            let mut new = Vec::new();
            let mut at = range.start;
            for edit in &members {
                new.extend_from_slice(&bytes[at..edit.span.start]);
                new.extend_from_slice(&edit.bytes);
                at = edit.span.end;
            }
            new.extend_from_slice(&bytes[at..range.end]);
            let old = line_text(&bytes[range.clone()], encoding);
            let new = line_text(&new, encoding);
            (old != new).then(|| ChangedLine {
                line: line_number(bytes, range.start),
                old,
                new,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Resolved, check_overlaps, quote, splice};
    use encoding_rs::UTF_8;
    use proptest::prelude::*;

    fn edit(start: usize, end: usize, text: &str) -> Resolved {
        Resolved {
            span: start..end,
            bytes: text.as_bytes().to_vec(),
            encoding: UTF_8,
        }
    }

    #[test]
    fn quotes_as_therion_reads() {
        assert_eq!(quote("a.th"), "a.th");
        assert_eq!(quote("my cave.th"), "\"my cave.th\"");
        assert_eq!(quote("a\"b"), "\"a\"\"b\"");
        assert_eq!(quote("#x"), "\"#x\"");
        assert_eq!(quote(""), "\"\"");
    }

    #[test]
    fn refuses_overlaps_and_cites_both() {
        let bytes = b"equate 1@a 2@b\n";
        let ok = [edit(7, 10, "x"), edit(10, 10, " "), edit(11, 14, "y")];
        assert!(check_overlaps("f", bytes, &ok).is_ok());
        let error = check_overlaps("f", bytes, &[edit(7, 10, "x"), edit(9, 12, "y")]).unwrap_err();
        assert_eq!(
            error.to_string(),
            "overlapping edits in f: f:1:8 `1@a` -> `x` and f:1:10 `a 2` -> `y`"
        );
        assert!(check_overlaps("f", bytes, &[edit(7, 10, "x"), edit(8, 8, "y")]).is_err());
        assert!(check_overlaps("f", bytes, &[edit(8, 8, "x"), edit(8, 8, "y")]).is_err());
    }

    /// The rule V-10, pair by pair: the reference of the one-pass check.
    fn overlap_pairwise(edits: &[Resolved]) -> bool {
        edits.iter().enumerate().any(|(index, a)| {
            edits[index + 1..]
                .iter()
                .any(|b| match (a.span.is_empty(), b.span.is_empty()) {
                    (false, false) => b.span.start < a.span.end,
                    (false, true) => a.span.start < b.span.start && b.span.start < a.span.end,
                    (true, false) => false,
                    (true, true) => a.span.start == b.span.start,
                })
        })
    }

    proptest! {
        /// The one-pass check refuses exactly the batches that overlap pair by pair.
        #[test]
        fn finds_every_overlap(
            spans in proptest::collection::vec((0usize..40, 0usize..6, 0u8..3), 0..10),
        ) {
            let bytes = [b'x'; 60];
            let mut edits: Vec<Resolved> = spans
                .iter()
                .map(|&(start, length, text)| edit(start, start + length, &text.to_string()))
                .collect();
            edits.sort_by(|a, b| {
                (a.span.start, a.span.end, &a.bytes).cmp(&(b.span.start, b.span.end, &b.bytes))
            });
            edits.dedup_by(|a, b| a.span == b.span && a.bytes == b.bytes);
            prop_assert_eq!(
                check_overlaps("f", &bytes, &edits).is_err(),
                overlap_pairwise(&edits)
            );
        }

        /// Edits that write back the bytes they replace leave the file unchanged; other edits
        /// change exactly their ranges.
        #[test]
        fn splices_exactly_the_ranges(
            text in "[ -~\n]{0,200}",
            cuts in proptest::collection::vec(0usize..200, 0..12),
        ) {
            let bytes = text.as_bytes();
            let mut cuts: Vec<usize> = cuts.into_iter().map(|cut| cut.min(bytes.len())).collect();
            cuts.sort_unstable();
            cuts.dedup();
            let same: Vec<Resolved> = cuts
                .chunks(2)
                .filter(|pair| pair.len() == 2)
                .map(|pair| edit(pair[0], pair[1], &text[pair[0]..pair[1]]))
                .collect();
            prop_assert!(check_overlaps("f", bytes, &same).is_ok());
            prop_assert_eq!(splice(bytes, &same), bytes.to_vec());
            let marked: Vec<Resolved> = same
                .iter()
                .map(|same| edit(same.span.start, same.span.end, "<>"))
                .collect();
            let mut expected = Vec::new();
            let mut at = 0;
            for edit in &marked {
                expected.extend_from_slice(&bytes[at..edit.span.start]);
                expected.extend_from_slice(b"<>");
                at = edit.span.end;
            }
            expected.extend_from_slice(&bytes[at..]);
            prop_assert_eq!(splice(bytes, &marked), expected);
        }
    }
}
