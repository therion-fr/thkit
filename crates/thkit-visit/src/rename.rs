//! Rename a survey, and fix every reference that goes through it (rules V-18 to V-20 of
//! `docs/specs/spec-visiteurs.md`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use thkit_parser::tree::{Arg, Block, BlockKind, Command, LineKind, Position, TextLine, Typed};
use thkit_parser::typed::TypedOption;

use crate::corpus::{Corpus, CorpusError};
use crate::edit::{Batch, EditError, quote};
use crate::relocate::TransformError;
use crate::visit::{Context, Visitor, walk_file, walk_files};

/// The batch that renames the survey of full name `full` (`b.part.cave`) to `new`, and fixes the
/// references (rules V-18 to V-20).
///
/// # Errors
///
/// [`TransformError::Refused`] if the survey does not exist, if `new` is not a Therion
/// identifier, or if a neighbour survey already has this name; [`TransformError::Edit`] if a
/// reference cannot be written in place.
pub fn rename_survey(corpus: &Corpus, full: &str, new: &str) -> Result<Batch, TransformError> {
    rename_survey_names(corpus, full, new).map(|(batch, _)| batch)
}

/// [`rename_survey`], with every full name of the survey, written as Therion writes it
/// (`b.part.cave`): the name asked for first, then one for each other context of the file that
/// defines it (rule V-18).
///
/// # Errors
///
/// As [`rename_survey`].
pub fn rename_survey_names(
    corpus: &Corpus,
    full: &str,
    new: &str,
) -> Result<(Batch, Vec<String>), TransformError> {
    let refuse = |reason: &str| {
        TransformError::Refused(format!(
            "cannot rename the survey {full} to {new}: {reason}"
        ))
    };
    if !is_keyword(new) {
        return Err(refuse("the new name is not a Therion identifier"));
    }
    let mut target: Vec<String> = full.split('.').map(str::to_owned).collect();
    target.reverse();
    if target.iter().any(|name| !is_keyword(name)) {
        return Err(refuse("the name is not a Therion survey name"));
    }
    let first = walk_rename(corpus, std::slice::from_ref(&target), new)?;
    // A file read under several surveys gives a survey several full names, one for each context
    // of the file: the rename follows every name of the survey asked for (rule V-18).
    let mut targets: Vec<Vec<String>> = Vec::new();
    let mut memo = BTreeMap::new();
    for (file, surveys) in &first.candidates {
        let own = corpus.context(file).len();
        let local = surveys.get(own..).unwrap_or_default();
        let names: Vec<Vec<String>> = full_contexts(corpus, file, &mut memo, &mut Vec::new())?
            .into_iter()
            .map(|context| {
                context
                    .iter()
                    .chain(local)
                    .chain(target.last())
                    .cloned()
                    .collect()
            })
            .collect();
        if names.contains(&target) {
            for name in names {
                if !targets.contains(&name) {
                    targets.push(name);
                }
            }
        }
    }
    if targets.is_empty() {
        return Err(refuse("the survey does not exist"));
    }
    let rename = if targets == [target.clone()] && first.defined > 0 {
        first
    } else {
        // The name asked for comes first: the other walks look for its last name.
        targets.sort_by_key(|name| name != &target);
        walk_rename(corpus, &targets, new)?
    };
    if rename.neighbour {
        return Err(refuse("a neighbour survey has this name"));
    }
    let names = rename
        .targets
        .iter()
        .map(|name| name.iter().rev().cloned().collect::<Vec<_>>().join("."))
        .collect();
    Ok((rename.batch, names))
}

/// Walks the corpus once, to rename the survey of these full names.
fn walk_rename<'a>(
    corpus: &Corpus,
    targets: &'a [Vec<String>],
    new: &'a str,
) -> Result<Rename<'a>, TransformError> {
    let mut rename = Rename {
        targets,
        new,
        batch: Batch::default(),
        defined: 0,
        candidates: Vec::new(),
        neighbour: false,
        error: None,
    };
    walk_files(corpus, &mut rename)?;
    match rename.error.take() {
        Some(error) => Err(error.into()),
        None => Ok(rename),
    }
}

/// Every survey context of `file`, outermost first: one for each chain of inclusions that
/// reads it. A file that no inclusion reads (a `thconfig`) has its own context.
fn full_contexts(
    corpus: &Corpus,
    file: &Path,
    memo: &mut BTreeMap<PathBuf, BTreeSet<Vec<String>>>,
    stack: &mut Vec<PathBuf>,
) -> Result<BTreeSet<Vec<String>>, CorpusError> {
    struct Where {
        positions: Vec<Position>,
        found: BTreeSet<Vec<String>>,
    }
    impl Visitor for Where {
        fn command(&mut self, command: &Command, context: &Context<'_>) {
            if command
                .args
                .iter()
                .any(|arg| self.positions.contains(&arg.position))
            {
                self.found.insert(context.surveys.to_vec());
            }
        }
    }
    if let Some(known) = memo.get(file) {
        return Ok(known.clone());
    }
    let mut by_file: BTreeMap<&PathBuf, Vec<Position>> = BTreeMap::new();
    for link in &corpus.links {
        if link.target == file
            && let Some(position) = link.position
        {
            by_file.entry(&link.file).or_default().push(position);
        }
    }
    let mut found = BTreeSet::new();
    // A cycle of inclusions, or no inclusion: the context of the corpus.
    if by_file.is_empty() || stack.iter().any(|seen| seen == file) {
        found.insert(corpus.context(file).to_vec());
        return Ok(found);
    }
    stack.push(file.to_path_buf());
    for (including, positions) in by_file {
        let tree = corpus.tree(including)?;
        let mut visitor = Where {
            positions,
            found: BTreeSet::new(),
        };
        walk_file(corpus, &tree, &mut visitor);
        // The walk sees the including file in its own context: keep the surveys around the
        // inclusion, and put each context of the including file before them.
        let own = corpus.context(including).len();
        let outer = full_contexts(corpus, including, memo, stack)?;
        for local in visitor.found {
            let local = local.get(own..).unwrap_or_default();
            for context in &outer {
                found.insert(context.iter().chain(local).cloned().collect());
            }
        }
    }
    stack.pop();
    memo.insert(file.to_path_buf(), found.clone());
    Ok(found)
}

/// `true` if Therion reads `text` as an identifier (`th_is_keyword`).
#[must_use]
pub fn is_keyword(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().enumerate().all(|(index, byte)| {
            byte.is_ascii_alphanumeric()
                || byte == b'_'
                || byte == b'/'
                || (byte == b'-' && index > 0)
        })
}

/// Renames the survey `target` (outermost first) to `new` in a survey path written from the
/// context `context` (outermost first): `written` is the path as Therion writes it, innermost
/// first. `None` if the written path does not go through the renamed survey (rule V-20).
#[must_use]
pub fn rename_in_path(
    written: &str,
    context: &[String],
    target: &[String],
    new: &str,
) -> Option<String> {
    if written.is_empty() {
        return None;
    }
    let mut segments: Vec<&str> = written.split('.').collect();
    segments.reverse();
    let full: Vec<&str> = context
        .iter()
        .map(String::as_str)
        .chain(segments.iter().copied())
        .collect();
    let renamed = target.len().checked_sub(1)?;
    let starts_with_target =
        full.len() >= target.len() && full.iter().zip(target).all(|(name, want)| name == want);
    if !starts_with_target || renamed < context.len() {
        return None;
    }
    segments[renamed - context.len()] = new;
    segments.reverse();
    Some(segments.join("."))
}

struct Rename<'a> {
    /// The full names of the survey, outermost first: one for each context of the file that
    /// defines it.
    targets: &'a [Vec<String>],
    new: &'a str,
    batch: Batch,
    defined: usize,
    /// Each survey of the same name as the renamed one, in any context: its file and the
    /// surveys around it, outermost first.
    candidates: Vec<(PathBuf, Vec<String>)>,
    neighbour: bool,
    error: Option<EditError>,
}

/// How an argument names a survey.
#[derive(Clone, Copy)]
enum Reference {
    /// `station@path`, or a scrap or map `name@path`.
    Station,
    /// `object@path:point`, in `join`.
    Object,
    /// `path`, the value of `-survey`.
    Survey,
    /// `select` and `unselect`: `object@path`, or the path of a survey alone.
    Selected,
}

impl Rename<'_> {
    fn renamed(&self, text: &str, context: &[String], reference: Reference) -> Option<String> {
        if text.contains(char::is_whitespace) {
            return None;
        }
        match reference {
            Reference::Survey => self.rename_path(text, context),
            Reference::Selected if !text.contains('@') => self.rename_path(text, context),
            Reference::Selected => self.renamed(text, context, Reference::Station),
            Reference::Station | Reference::Object => {
                let (name, rest) = text.split_once('@')?;
                let (path, point) = match reference {
                    Reference::Object => match rest.split_once(':') {
                        Some((path, point)) => (path, Some(point)),
                        None => (rest, None),
                    },
                    _ => (rest, None),
                };
                let path = self.rename_path(path, context)?;
                Some(match point {
                    Some(point) => format!("{name}@{path}:{point}"),
                    None => format!("{name}@{path}"),
                })
            }
        }
    }

    fn fix(&mut self, file: &Path, arg: &Arg, context: &[String], reference: Reference) {
        if let Some(value) = self.renamed(&arg.text, context, reference)
            && let Err(error) = self.batch.replace_arg(file, arg, &value)
        {
            self.error.get_or_insert(error);
        }
    }

    fn rename_path(&self, written: &str, context: &[String]) -> Option<String> {
        self.targets
            .iter()
            .find_map(|target| rename_in_path(written, context, target, self.new))
    }

    fn is_target(&self, context: &[String], id: &str) -> bool {
        self.targets.iter().any(|target| {
            context.len() + 1 == target.len()
                && context.iter().zip(target).all(|(a, b)| a == b)
                && target.last().is_some_and(|last| last == id)
        })
    }

    fn is_sibling(&self, context: &[String]) -> bool {
        self.targets.iter().any(|target| {
            context.len() + 1 == target.len() && context.iter().zip(target).all(|(a, b)| a == b)
        })
    }
}

impl Visitor for Rename<'_> {
    fn enter_block(&mut self, block: &Block, context: &Context<'_>) {
        let Typed::Survey { id } = block.open.typed else {
            return;
        };
        let Some(arg) = block.open.arg(id) else {
            return;
        };
        let file = &context.file.path;
        if self.targets[0].last() == Some(&arg.text) {
            self.candidates
                .push((file.clone(), context.surveys.to_vec()));
        }
        if self.is_target(context.surveys, &arg.text) {
            self.defined += 1;
            if let Err(error) = self.batch.replace_arg(file, arg, self.new) {
                self.error.get_or_insert(error);
            }
            if let Some(close) = &block.close
                && let Some(name) = close.args.first()
                && name.text == arg.text
                && let Err(error) = self.batch.replace_arg(file, name, self.new)
            {
                self.error.get_or_insert(error);
            }
        } else if self.is_sibling(context.surveys) && arg.text == self.new {
            self.neighbour = true;
        }
    }

    fn line(&mut self, line: &TextLine, context: &Context<'_>) {
        // `xtherion` keeps the station that places an image by its full name.
        if !matches!(line.kind, LineKind::XTherion { .. }) {
            return;
        }
        let bytes = &context.file.bytes[line.line.span.clone()];
        let mut start = 0;
        while start < bytes.len() {
            let delimiter = |byte: u8| byte.is_ascii_whitespace() || byte == b'{' || byte == b'}';
            if delimiter(bytes[start]) {
                start += 1;
                continue;
            }
            let end = bytes[start..]
                .iter()
                .position(|&byte| delimiter(byte))
                .map_or(bytes.len(), |offset| start + offset);
            if let Ok(word) = std::str::from_utf8(&bytes[start..end])
                && let Some(value) = self.renamed(word, &[], Reference::Station)
            {
                let at = line.line.span.start;
                self.batch
                    .replace(&context.file.path, at + start..at + end, value);
            }
            start = end;
        }
    }

    fn command(&mut self, command: &Command, context: &Context<'_>) {
        let file = context.file.path.clone();
        // Therion reads the options of `survey` inside the survey.
        let inside: Vec<String>;
        let surveys = match (&command.typed, context.innermost()) {
            (Typed::Survey { id }, _) if context.in_data() => {
                inside = context
                    .surveys
                    .iter()
                    .cloned()
                    .chain(command.arg(*id).map(|arg| arg.text.clone()))
                    .collect();
                inside.as_slice()
            }
            _ => context.surveys,
        };
        let mut fixes: Vec<(usize, Reference)> = Vec::new();
        match &command.typed {
            Typed::Equate { stations } => {
                fixes.extend(stations.iter().map(|&index| (index, Reference::Station)));
            }
            Typed::Join { objects } => {
                fixes.extend(objects.iter().map(|&index| (index, Reference::Object)));
            }
            Typed::Fix { station } => fixes.push((*station, Reference::Station)),
            Typed::Select { object } => fixes.push((*object, Reference::Selected)),
            _ => {}
        }
        for option in &command.options {
            match option {
                TypedOption::Entrance { station } => fixes.push((*station, Reference::Station)),
                TypedOption::Survey { id } => fixes.push((*id, Reference::Survey)),
                TypedOption::Sketch { .. } => {}
            }
        }
        // `-name` of a point of a scrap names a station.
        if context.innermost() == Some(BlockKind::Scrap) {
            for (index, arg) in command.args.iter().enumerate() {
                if arg.text == "-name" {
                    fixes.push((index + 1, Reference::Station));
                }
            }
        }
        // Every word of a line of data of a centreline, and every object of a map.
        let data_line = matches!(
            context.innermost(),
            Some(BlockKind::Centreline | BlockKind::Map)
        );
        if data_line && context.in_data() {
            fixes.extend((0..command.args.len()).map(|index| (index, Reference::Station)));
            if let Some(value) = self.renamed(&command.name, surveys, Reference::Station) {
                match command.name_span.clone() {
                    Some(span) => self.batch.replace(&file, span, quote(&value)),
                    None => {
                        self.error.get_or_insert(EditError::Cut {
                            place: format!(
                                "{}:{}:{}",
                                file.display(),
                                command.position.line,
                                command.position.column
                            ),
                            text: command.name.clone(),
                        });
                    }
                }
            }
        }
        for (index, reference) in fixes {
            if let Some(arg) = command.arg(index) {
                self.fix(&file, arg, surveys, reference);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{is_keyword, rename_in_path};

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn renames_the_segment_written_in_the_reference() {
        let target = names(&["cave", "part", "b"]);
        let rename = |written: &str, context: &[&str]| {
            rename_in_path(written, &names(context), &target, "bb")
        };
        assert_eq!(rename("b.part.cave", &[]), Some("bb.part.cave".to_owned()));
        assert_eq!(rename("b.part", &["cave"]), Some("bb.part".to_owned()));
        assert_eq!(rename("x.b", &["cave", "part"]), Some("x.bb".to_owned()));
        // Inside the renamed survey, the written path does not name it.
        assert_eq!(rename("x", &["cave", "part", "b"]), None);
        assert_eq!(rename("c.part", &["cave"]), None);
        assert_eq!(rename("part", &["cave"]), None);
        assert_eq!(rename("", &["cave", "part"]), None);
    }

    #[test]
    fn knows_therion_identifiers() {
        assert!(is_keyword("b2_x-y"));
        assert!(!is_keyword("-b"));
        assert!(!is_keyword("a.b"));
        assert!(!is_keyword(""));
    }
}
