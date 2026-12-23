//! Move or rename a file, and fix every path that names it (rules V-14 to V-17 of
//! `docs/specs/spec-visiteurs.md`).

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use thkit_parser::Link;
use thkit_parser::paths::normalize;
use thkit_parser::tree::{Arg, Command, FileKind, LineKind, Position, SourceFile};

use crate::corpus::{Corpus, CorpusError};
use crate::edit::{Batch, EditError};
use crate::references::image_args;
use crate::visit::{Context, Visitor, walk_files};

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
/// `from` is a data file of the corpus, or a file that the corpus names: an image, a sketch, an
/// import. [`Batch::plan`] then gives the lines rewritten, without writing anything.
///
/// # Errors
///
/// [`TransformError::Refused`] if the file is a configuration file, if no project reads or names
/// it, if a path cannot be written in place, or if Therion would find another file first.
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
    if !to.starts_with(&corpus.root) {
        return Err(refuse(
            "the new path lies outside the repository".to_owned(),
        ));
    }
    if to.to_string_lossy().contains(char::is_control) {
        return Err(refuse("the new path holds a control character".to_owned()));
    }
    let mut batch = Batch::default();
    let read = match corpus.file(&from).map(|file| file.kind) {
        Some(FileKind::Config) => {
            return Err(refuse("a configuration file does not move".to_owned()));
        }
        Some(FileKind::Data) => {
            batch.move_file(&from, &to);
            true
        }
        None => {
            batch.move_named_file(&from, &to);
            false
        }
    };
    let old_folder = parent(&from);
    let new_folder = parent(&to);
    if let Some(reason) = finds_a_missing_inclusion(corpus, &to) {
        return Err(refuse(reason));
    }
    let mut trees: HashMap<PathBuf, SourceFile> = HashMap::new();
    let exists_after = |path: &Path| path == to || (path != from && corpus.is_file(path));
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
    let by_image = fix_images(corpus, &from, &to, &mut batch)?;
    if !read && !by_image && corpus.links.iter().all(|link| link.target != from) {
        return Err(refuse("no project reads or names the file".to_owned()));
    }
    Ok(batch)
}

/// Fixes the paths of images that the move changes. `true` if one of them leads to the moved file.
fn fix_images(
    corpus: &Corpus,
    from: &Path,
    to: &Path,
    batch: &mut Batch,
) -> Result<bool, TransformError> {
    let mut images = ImagePaths {
        from,
        to,
        named: false,
        batch,
        error: None,
    };
    walk_files(corpus, &mut images)?;
    match images.error {
        Some(error) => Err(error),
        None => Ok(images.named),
    }
}

/// The paths of images that the move changes: those that lead to the moved file, in every file,
/// and those that the moved file holds, read from its folder (rules V-14 and V-16).
struct ImagePaths<'a> {
    from: &'a Path,
    to: &'a Path,
    /// `true` once a path leads to the moved file.
    named: bool,
    batch: &'a mut Batch,
    error: Option<TransformError>,
}

impl ImagePaths<'_> {
    /// The new text of a path that `file` holds; `None` if it does not change.
    fn rebase(&mut self, file: &Path, text: &str) -> Option<String> {
        if text.is_empty() {
            return None;
        }
        let old_folder = parent(file);
        let new_folder = if file == self.from {
            parent(self.to)
        } else {
            old_folder.clone()
        };
        let absolute = Path::new(text).is_absolute();
        let mut target = normalize(&old_folder.join(text));
        if target == self.from {
            self.named = true;
            target = self.to.to_path_buf();
        } else if absolute || old_folder == new_folder {
            // Every other path still names the same file.
            return None;
        }
        let rebased = if absolute {
            target.to_string_lossy().into_owned()
        } else {
            relative_path(&new_folder, &target)
        };
        (rebased != text).then_some(rebased)
    }

    fn fix(&mut self, file: &Path, arg: &Arg) {
        if let Some(value) = self.rebase(file, &arg.text)
            && let Err(error) = self.batch.replace_arg(file, arg, &value)
        {
            self.error.get_or_insert(error.into());
        }
    }
}

impl Visitor for ImagePaths<'_> {
    fn line(&mut self, line: &thkit_parser::tree::TextLine, context: &Context<'_>) {
        let LineKind::XTherion { image: Some(image) } = &line.kind else {
            return;
        };
        let file = &context.file.path;
        let Some(span) = image.span.clone() else {
            self.fix(file, image);
            return;
        };
        let Some(value) = self.rebase(file, &image.text) else {
            return;
        };
        if let Some(word) = tcl_word(&value) {
            self.batch.replace(file, span, word);
        } else {
            self.error.get_or_insert(TransformError::Refused(format!(
                "XTherion cannot read `{value}`"
            )));
        }
    }

    fn command(&mut self, command: &Command, context: &Context<'_>) {
        for (_, arg) in image_args(command) {
            self.fix(&context.file.path, arg);
        }
    }
}

/// An element of the Tcl list that `XTherion` writes: braces around a name with a blank or with a
/// character that Tcl reads. `None` if the braces of the name do not match, or if a `\` would
/// change the meaning of a brace.
fn tcl_word(value: &str) -> Option<String> {
    if !value.contains(|c: char| c.is_whitespace() || "\"{}[]$;\\".contains(c)) {
        return Some(value.to_owned());
    }
    let mut depth = 0_usize;
    let mut escaped = false;
    for character in value.chars() {
        match character {
            '{' | '}' if escaped => return None,
            '{' => depth += 1,
            '}' => depth = depth.checked_sub(1)?,
            _ => {}
        }
        escaped = character == '\\' && !escaped;
    }
    (depth == 0 && !escaped).then(|| format!("{{{value}}}"))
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

/// The argument that holds the name of a link. `trees` keeps each file parsed once.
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
    use super::{relative_path, tcl_word};
    use std::path::Path;

    #[test]
    fn writes_relative_paths_on_several_levels() {
        let rel = |base: &str, target: &str| relative_path(Path::new(base), Path::new(target));
        assert_eq!(rel("/r/a", "/r/a/b.th"), "b.th");
        assert_eq!(rel("/r/a/b", "/r/c/d.th"), "../../c/d.th");
        assert_eq!(rel("/r", "/r/a/b/c.th"), "a/b/c.th");
    }

    #[test]
    fn writes_an_element_of_a_tcl_list() {
        let word = |value: &str| tcl_word(value);
        assert_eq!(word("img/a.png").as_deref(), Some("img/a.png"));
        assert_eq!(word("my scan.png").as_deref(), Some("{my scan.png}"));
        assert_eq!(word("a$b[1].png").as_deref(), Some("{a$b[1].png}"));
        assert_eq!(word("a{1}.png").as_deref(), Some("{a{1}.png}"));
        for refused in ["a{.png", "a}{.png", "a\\{b}", "a\\"] {
            assert_eq!(word(refused), None, "{refused}");
        }
    }
}
