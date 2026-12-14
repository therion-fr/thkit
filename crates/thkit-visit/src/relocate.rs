//! Move or rename a file, and fix every path that names it (rules V-14 to V-17 of
//! `docs/specs/spec-visiteurs.md`).

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use thkit_parser::Link;
use thkit_parser::paths::normalize;
use thkit_parser::tree::{Arg, Command, FileKind, LineKind, Position, SourceFile, Typed};
use thkit_parser::typed::TypedOption;

use crate::corpus::{Corpus, CorpusError};
use crate::edit::{Batch, EditError};
use crate::visit::{Context, Visitor, walk_file};

/// Error of a transformation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransformError {
    /// The transformation is refused.
    #[error("{0}")]
    Refused(String),
    /// An edit cannot be written.
    #[error(transparent)]
    Edit(#[from] EditError),
    /// A file of the corpus cannot be read.
    #[error("{0}")]
    Read(String),
}

impl From<CorpusError> for TransformError {
    fn from(error: CorpusError) -> Self {
        Self::Read(error.to_string())
    }
}

/// The batch that moves `from` to `to` and fixes the paths (rules V-14 to V-17). Both paths are
/// absolute, or relative to the root of the corpus.
///
/// # Errors
///
/// [`TransformError::Refused`] if the file is not a data file of the corpus, if a path cannot be
/// written in place, or if Therion would find another file first.
pub fn move_file(corpus: &Corpus, from: &Path, to: &Path) -> Result<Batch, TransformError> {
    let from = normalize(&corpus.root.join(from));
    let to = normalize(&corpus.root.join(to));
    let refuse = |reason: String| {
        TransformError::Refused(format!(
            "cannot move {} to {}: {reason}",
            corpus.shown(&from),
            corpus.shown(&to)
        ))
    };
    let Some(file) = corpus.file(&from) else {
        return Err(refuse("the file is not in the corpus".to_owned()));
    };
    if !to.starts_with(&corpus.root) {
        return Err(refuse(
            "the new path lies outside the repository".to_owned(),
        ));
    }
    let file = corpus.parse(file)?;
    if file.kind == FileKind::Config {
        return Err(refuse("a configuration file does not move".to_owned()));
    }
    let old_folder = parent(&from);
    let new_folder = parent(&to);
    let mut batch = Batch::default();
    batch.move_file(&from, &to);
    if let Some(reason) = finds_a_missing_inclusion(corpus, &to) {
        return Err(refuse(reason));
    }
    let mut trees: HashMap<PathBuf, SourceFile> = HashMap::new();
    let exists_after = |path: &Path| path == to || (path != from && path.is_file());
    for link in &corpus.links {
        let target = if link.target == from {
            to.clone()
        } else {
            link.target.clone()
        };
        let (folders, folder) = if link.file == from {
            let moved = |folder: &PathBuf| {
                if *folder == old_folder {
                    new_folder.clone()
                } else {
                    folder.clone()
                }
            };
            (
                link.folders.iter().map(moved).collect(),
                moved(&link.folder),
            )
        } else if link.target == from {
            (link.folders.clone(), link.folder.clone())
        } else {
            // Another inclusion: the moved file must not come before its target.
            if shadows(link, &to) {
                return Err(refuse(format!(
                    "`{} {}` in {} would find the moved file before {}",
                    link.command,
                    link.name,
                    corpus.shown(&link.file),
                    corpus.shown(&link.target)
                )));
            }
            continue;
        };
        let name = new_name(link, &from, &folder, &target);
        if let Some(found) = resolve(&name, &folders, &link.suffixes, exists_after)
            && found != target
        {
            return Err(refuse(format!(
                "`{} {name}` in {} would find {} first",
                link.command,
                corpus.shown(&link.file),
                corpus.shown(&found)
            )));
        }
        if name != link.name {
            let arg = link_arg(corpus, link, &mut trees)?.ok_or_else(|| {
                refuse(format!(
                    "the name of `{} {}` in {} cannot be found",
                    link.command,
                    link.name,
                    corpus.shown(&link.file)
                ))
            })?;
            batch.replace_arg(&link.file, &arg, &name)?;
        }
    }
    let mut own = OwnPaths {
        old_folder: &old_folder,
        new_folder: &new_folder,
        batch: &mut batch,
        error: None,
    };
    walk_file(corpus, &file, &mut own);
    if let Some(error) = own.error {
        return Err(error.into());
    }
    Ok(batch)
}

/// The paths of the moved file that Therion reads from its folder: `-sketch`, the image of
/// `xtherion`, `bitmap`, `map-image` (rule V-16).
struct OwnPaths<'a> {
    old_folder: &'a Path,
    new_folder: &'a Path,
    batch: &'a mut Batch,
    error: Option<EditError>,
}

impl OwnPaths<'_> {
    fn rebase(&self, text: &str) -> Option<String> {
        // Same folder: every relative path still names the same file.
        if self.old_folder == self.new_folder || text.is_empty() || Path::new(text).is_absolute() {
            return None;
        }
        let target = normalize(&self.old_folder.join(text));
        let rebased = relative_path(self.new_folder, &target);
        (rebased != text).then_some(rebased)
    }

    fn fix(&mut self, file: &Path, arg: &Arg) {
        if let Some(value) = self.rebase(&arg.text)
            && let Err(error) = self.batch.replace_arg(file, arg, &value)
        {
            self.error.get_or_insert(error);
        }
    }
}

impl Visitor for OwnPaths<'_> {
    fn line(&mut self, line: &thkit_parser::tree::TextLine, context: &Context<'_>) {
        let LineKind::XTherion { image: Some(image) } = &line.kind else {
            return;
        };
        let Some(value) = self.rebase(&image.text) else {
            return;
        };
        match image.span.clone() {
            // XTherion writes a Tcl list: braces around a name with blanks.
            Some(span) if value.contains(char::is_whitespace) => {
                self.batch
                    .replace(&context.file.path, span, format!("{{{value}}}"));
            }
            Some(span) => self.batch.replace(&context.file.path, span, value),
            None => self.fix(&context.file.path, image),
        }
    }

    fn command(&mut self, command: &Command, context: &Context<'_>) {
        let mut paths = Vec::new();
        match command.typed {
            Typed::Bitmap { path } | Typed::MapImage { path } => paths.push(path),
            _ => {}
        }
        for option in &command.options {
            if let TypedOption::Sketch { path } = option {
                paths.push(*path);
            }
        }
        for index in paths {
            if let Some(arg) = command.arg(index) {
                self.fix(&context.file.path, arg);
            }
        }
    }
}

/// The name that a link writes after the move: the old name if neither its target nor its
/// folder changes, else the path of the target from the folder, without the suffix that Therion
/// adds if the old name had none (rule V-15).
fn new_name(link: &Link, from: &Path, folder: &Path, target: &Path) -> String {
    let strip = |path: String| match path.strip_suffix(link.suffix) {
        Some(stripped) if !link.suffix.is_empty() => stripped.to_owned(),
        _ => path,
    };
    let absolute = Path::new(&link.name).is_absolute();
    if link.target != from && (absolute || folder == link.folder) {
        link.name.clone()
    } else if absolute {
        strip(target.to_string_lossy().into_owned())
    } else {
        strip(relative_path(folder, target))
    }
}

/// `true` if `path` is a candidate of the link that Therion tries before the target of the link.
/// The test is lexical: it reads no file.
fn shadows(link: &Link, path: &Path) -> bool {
    for folder in &link.folders {
        for suffix in &link.suffixes {
            let candidate = normalize(&folder.join(format!("{}{suffix}", link.name)));
            if candidate == link.target {
                return false;
            }
            if candidate == path {
                return true;
            }
        }
    }
    false
}

/// The first candidate that exists, as Therion searches: each folder, each suffix.
fn resolve(
    name: &str,
    folders: &[PathBuf],
    suffixes: &[&str],
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    folders.iter().find_map(|folder| {
        suffixes.iter().find_map(|suffix| {
            let candidate = normalize(&folder.join(format!("{name}{suffix}")));
            exists(&candidate).then_some(candidate)
        })
    })
}

/// The argument that holds the name of a link.
/// Why a move to `to` would change a project: an inclusion not found today would find the
/// moved file.
fn finds_a_missing_inclusion(corpus: &Corpus, to: &Path) -> Option<String> {
    corpus.projects.iter().find_map(|project| {
        project
            .missing
            .iter()
            .find(|missing| missing.tried.iter().any(|tried| normalize(tried) == to))
            .map(|missing| {
                format!(
                    "`{}` in {}, not found today, would find the moved file",
                    missing.name,
                    corpus.shown(&missing.file)
                )
            })
    })
}

/// The argument that names the target of a link. `trees` keeps each file parsed once.
fn link_arg(
    corpus: &Corpus,
    link: &Link,
    trees: &mut HashMap<PathBuf, SourceFile>,
) -> Result<Option<Arg>, CorpusError> {
    let Some(position) = link.position else {
        return Ok(None);
    };
    let file = match trees.entry(link.file.clone()) {
        std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
        std::collections::hash_map::Entry::Vacant(entry) => entry.insert(corpus.tree(&link.file)?),
    };
    Ok(arg_at(file, position))
}

/// The argument of a file that starts at `position`.
#[must_use]
pub fn arg_at(file: &SourceFile, position: Position) -> Option<Arg> {
    file.commands()
        .into_iter()
        .flat_map(|(_, command)| command.args.iter())
        .find(|arg| arg.position == position)
        .cloned()
}

fn parent(path: &Path) -> PathBuf {
    path.parent().map_or_else(PathBuf::new, Path::to_path_buf)
}

/// `target` relative to the folder `base`, with `/` separators and `..` where needed. Both
/// paths are absolute and normalized.
#[must_use]
pub fn relative_path(base: &Path, target: &Path) -> String {
    let base: Vec<Component<'_>> = base.components().collect();
    let target: Vec<Component<'_>> = target.components().collect();
    let common = base.iter().zip(&target).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".to_owned(); base.len() - common];
    parts.extend(
        target[common..]
            .iter()
            .map(|part| part.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::relative_path;
    use std::path::Path;

    #[test]
    fn writes_relative_paths_on_several_levels() {
        let rel = |base: &str, target: &str| relative_path(Path::new(base), Path::new(target));
        assert_eq!(rel("/r/a", "/r/a/b.th"), "b.th");
        assert_eq!(rel("/r/a/b", "/r/c/d.th"), "../../c/d.th");
        assert_eq!(rel("/r", "/r/a/b/c.th"), "a/b/c.th");
    }
}
