//! The paths that a corpus names (rule V-28 of `docs/specs/spec-visiteurs.md`): each file that a
//! project reads or wants to read, with the line that names it.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use thkit_parser::paths::normalize;
use thkit_parser::tree::{Arg, Command, Line, LineKind, Position, SourceFile, TextLine, Typed};
use thkit_parser::typed::TypedOption;

use crate::corpus::{Corpus, CorpusError};
use crate::edit::{line_end, line_text};
use crate::visit::{Context, Visitor, walk_files};

/// A path that a file of the corpus names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// The file that holds the path.
    pub file: PathBuf,
    /// Where the path starts.
    pub position: Position,
    /// The physical line that holds the path, without its line end: the same number and the same
    /// text as [`ChangedLine`](crate::ChangedLine) gives if a batch changes the path.
    /// The references of one physical line share one text.
    pub text: Arc<str>,
    /// What names the path: `input`, `source`, `import`, `bitmap`, `map-image`, `-sketch`, or
    /// `xth_me_image_insert` for the background image of `XTherion`.
    pub command: &'static str,
    /// The path as the file writes it.
    pub name: String,
    /// The normalized path of the file named. For an inclusion that no candidate satisfies, the
    /// name in the first folder that Therion searches, without a suffix added.
    pub target: PathBuf,
    /// `true` if the target is a file inside the root of the corpus. A target outside the root is
    /// absent, and the disk is not tested.
    pub present: bool,
}

/// Every path that the files of the corpus name, file by file in the order of first reading, then
/// in the order of the file. The outputs of `export` are not read: they are left out.
///
/// An inclusion can lead to several files, one for each project that reads its file: it then gives
/// one reference for each target.
///
/// # Errors
///
/// [`CorpusError::Io`] if a file of the corpus cannot be read.
pub fn references(corpus: &Corpus) -> Result<Vec<Reference>, CorpusError> {
    let mut finder = Finder {
        corpus,
        found: HashMap::new(),
        missing: HashMap::new(),
        present: HashMap::new(),
        last_line: None,
        references: Vec::new(),
    };
    for link in &corpus.links {
        // Without a position, no command of the tree matches the link.
        let Some(position) = link.position else {
            continue;
        };
        let targets = finder
            .found
            .entry((&link.file, position, &link.name))
            .or_default();
        if !targets.contains(&link.target.as_path()) {
            targets.push(&link.target);
        }
    }
    for project in &corpus.projects {
        for missing in &project.missing {
            finder
                .missing
                .entry((&missing.file, missing.line, &missing.name))
                .or_default()
                .insert(&project.thconfig);
        }
    }
    walk_files(corpus, &mut finder)?;
    Ok(finder.references)
}

/// The arguments of a command that name an image, which Therion reads from the folder of the file,
/// each with the word that introduces it.
pub(crate) fn image_args(command: &Command) -> Vec<(&'static str, &Arg)> {
    let typed = match command.typed {
        Typed::Bitmap { path } => Some(("bitmap", path)),
        Typed::MapImage { path } => Some(("map-image", path)),
        _ => None,
    };
    let sketches = command.options.iter().filter_map(|option| match option {
        TypedOption::Sketch { path } => Some(("-sketch", *path)),
        _ => None,
    });
    typed
        .into_iter()
        .chain(sketches)
        .filter_map(|(word, index)| Some((word, command.arg(index)?)))
        .collect()
}

struct Finder<'a> {
    corpus: &'a Corpus,
    /// The targets of each inclusion resolved: its file, its place, its name.
    found: HashMap<(&'a Path, Position, &'a str), Vec<&'a Path>>,
    /// The `thconfig` of the projects that miss an inclusion: its file, its last line, its name.
    missing: HashMap<(&'a Path, usize, &'a str), BTreeSet<&'a Path>>,
    /// The targets already tested on the disk.
    present: HashMap<PathBuf, bool>,
    /// The physical line of the last reference, in the file being read: its number and its text.
    last_line: Option<(usize, Arc<str>)>,
    references: Vec<Reference>,
}

/// Where a path stands in its file.
struct Place<'a> {
    line: &'a Line,
    position: Position,
}

impl Finder<'_> {
    fn is_present(&mut self, target: &Path) -> bool {
        if let Some(&present) = self.present.get(target) {
            return present;
        }
        let present = target.starts_with(&self.corpus.root) && self.corpus.is_file(target);
        self.present.insert(target.to_path_buf(), present);
        present
    }

    /// The text of the physical line of a place, shared by the consecutive places of that line.
    fn text(&mut self, context: &Context<'_>, place: &Place<'_>) -> Arc<str> {
        let number = place.position.line;
        if let Some((last, text)) = &self.last_line
            && *last == number
        {
            return Arc::clone(text);
        }
        let text: Arc<str> = physical_line(&context.file.bytes, place).into();
        self.last_line = Some((number, Arc::clone(&text)));
        text
    }

    fn push(
        &mut self,
        context: &Context<'_>,
        place: &Place<'_>,
        command: &'static str,
        name: &str,
        target: PathBuf,
        present: bool,
    ) {
        let text = self.text(context, place);
        self.references.push(Reference {
            file: context.file.path.clone(),
            position: place.position,
            text,
            command,
            name: name.to_owned(),
            target,
            present,
        });
    }

    /// `input`, `source` or `import`: the loader has resolved it, or noted it as missing. A
    /// command that the loader does not read, such as `input` in a `layout` of a configuration,
    /// is in neither list.
    fn inclusion(
        &mut self,
        context: &Context<'_>,
        place: &Place<'_>,
        command: &'static str,
        name: &str,
    ) {
        let file = context.file.path.as_path();
        let found = self.found.get(&(file, place.position, name)).cloned();
        for target in found.unwrap_or_default() {
            let present = self.is_present(target);
            self.push(context, place, command, name, target.to_path_buf(), present);
        }
        let missing: BTreeSet<PathBuf> = self
            .missing
            .get(&(file, place.line.last, name))
            .into_iter()
            .flatten()
            .map(|thconfig| {
                // Therion searches a source first in its working folder.
                let base = if command == "source" { thconfig } else { file };
                normalize(&folder(base).join(name))
            })
            .collect();
        for target in missing {
            self.push(context, place, command, name, target, false);
        }
    }

    fn image(
        &mut self,
        context: &Context<'_>,
        place: &Place<'_>,
        command: &'static str,
        name: &str,
    ) {
        if name.is_empty() {
            return;
        }
        let target = normalize(&folder(&context.file.path).join(name));
        let present = self.is_present(&target);
        self.push(context, place, command, name, target, present);
    }
}

impl Visitor for Finder<'_> {
    fn enter_file(&mut self, _file: &SourceFile) {
        self.last_line = None;
    }

    fn line(&mut self, line: &TextLine, context: &Context<'_>) {
        if let LineKind::XTherion { image: Some(image) } = &line.kind {
            let place = Place {
                line: &line.line,
                position: image.position,
            };
            self.image(context, &place, "xth_me_image_insert", &image.text);
        }
    }

    fn command(&mut self, command: &Command, context: &Context<'_>) {
        let place = |arg: &Arg| Place {
            line: &command.line,
            position: arg.position,
        };
        if let (Some(word), Some(arg)) = (inclusion_word(&command.name), command.args.first()) {
            self.inclusion(context, &place(arg), word, &arg.text);
        }
        for (word, arg) in image_args(command) {
            self.image(context, &place(arg), word, &arg.text);
        }
    }
}

fn inclusion_word(name: &str) -> Option<&'static str> {
    ["input", "source", "import"]
        .into_iter()
        .find(|word| *word == name)
}

fn folder(file: &Path) -> &Path {
    file.parent().unwrap_or(Path::new(""))
}

/// The text of the physical line of a place: one of the lines that its logical line joins.
fn physical_line(bytes: &[u8], place: &Place<'_>) -> String {
    let mut start = place.line.span.start;
    for _ in place.line.first..place.position.line {
        start = (line_end(bytes, start) + 1).min(bytes.len());
    }
    line_text(&bytes[start..line_end(bytes, start)], place.line.encoding)
}
