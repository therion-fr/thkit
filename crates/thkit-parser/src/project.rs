//! Loading of a Therion project: the files that a `thconfig` reaches, the inclusions that it
//! cannot find, its exports (rules S-06 to S-15), the tree of its surveys and the occurrences of
//! its names and paths (rules P-20 to P-22).
//!
//! Every file is parsed into its lossless tree ([`crate::tree`]); the project follows the
//! inclusions on the trees. In a data file, `input` and `encoding` count everywhere, as `thinput`
//! reads them before any block.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::export::{Export, parse_export};
use crate::occurrences::{Occurrence, occurrences};
use crate::paths::normalize;
use crate::text::{CommandParts, command_parts};
use crate::tree::{
    Block, BlockKind, Command, FileKind, LineKind, Node, Position, SourceFile, Typed, parse,
};

/// Suffixes that Therion tries on the name of a data file (`thdatareader.cxx`).
const DATA_SUFFIXES: [&str; 3] = ["", ".th", ".th2"];

/// Role of a file in a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileRole {
    /// The `thconfig` or a configuration file that it loads with `input`.
    Config,
    /// A data file (`.th`, `.th2`…), loaded by `source` or by `input` in a data file.
    Data,
    /// A file in another format (Survex `.3d`, `.plt`…) that a data file loads with `import`.
    Import,
    /// `therion.ini` in the folder of the `thconfig`: Therion reads it from its working folder
    /// before the configuration.
    Init,
}

/// A file that the project reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFile {
    /// Normalized path of the file.
    pub path: PathBuf,
    /// Role of the file.
    pub role: FileRole,
}

/// An inclusion (`input` or `source`) that the reader cannot find.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingInclude {
    /// File that holds the command.
    pub file: PathBuf,
    /// Line of the command.
    pub line: usize,
    /// Name given to the command.
    pub name: String,
    /// Paths tried, in the order of Therion.
    pub tried: Vec<PathBuf>,
}

/// A command that the reader reads differently from what its author probably meant: Therion
/// stops on most of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// File that holds the command.
    pub file: PathBuf,
    /// Line of the command.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

/// An inclusion that the parser has resolved: `input`, `source` or `import` (rules S-07 to S-10).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Link {
    /// File that holds the command.
    pub file: PathBuf,
    /// The command: `input`, `source` or `import`.
    pub command: &'static str,
    /// Where the name stands; `None` for an `input` on a line of layout code.
    pub position: Option<Position>,
    /// The name given to the command.
    pub name: String,
    /// The file found.
    pub target: PathBuf,
    /// The folder in which it was found.
    pub folder: PathBuf,
    /// The suffix that Therion added to the name: empty, `.th` or `.th2`.
    pub suffix: &'static str,
    /// The folders that Therion searches, in order.
    pub folders: Vec<PathBuf>,
    /// The suffixes that Therion tries in each folder, in order.
    pub suffixes: Vec<&'static str>,
}

/// The `survey` that holds the first inclusion of a data file (rule V-02 of
/// `docs/specs/spec-visiteurs.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileContext {
    /// The data file.
    pub file: PathBuf,
    /// The names of the surveys that hold its inclusion, outermost first.
    pub surveys: Vec<String>,
}

/// A `survey` of the project, with the surveys that it holds (rule P-22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurveyNode {
    /// Name of the survey.
    pub id: String,
    /// File that defines it.
    pub file: PathBuf,
    /// Where the name stands.
    pub position: Position,
    /// The surveys inside it, in the order of reading.
    pub children: Vec<SurveyNode>,
}

/// What a `thconfig` reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// Normalized path of the `thconfig`.
    pub thconfig: PathBuf,
    /// Files read, in the order of their first reading: `therion.ini` first if it exists, then
    /// the `thconfig`.
    pub files: Vec<ProjectFile>,
    /// Inclusions not found.
    pub missing: Vec<MissingInclude>,
    /// Paths tried, and absent, before an inclusion was found: creating one of them makes
    /// Therion read it instead (rule S-18).
    pub shadowing: Vec<PathBuf>,
    /// Exports, in the order of the configuration.
    pub exports: Vec<Export>,
    /// Commands not understood.
    pub diagnostics: Vec<Diagnostic>,
    /// Number of `source` commands of the configuration, blocks included.
    pub sources: usize,
    /// The top-level surveys of the project, with their tree. A file read twice gives its
    /// surveys under its first inclusion only.
    pub surveys: Vec<SurveyNode>,
    /// Occurrences of names and paths in the configuration and data files: file by file, in the
    /// order of the first reading of each file, then in the order of the file.
    pub occurrences: Vec<Occurrence>,
}

impl Project {
    /// The configuration files that the `thconfig` loads with `input`.
    pub fn config_inputs(&self) -> impl Iterator<Item = &Path> {
        self.files
            .iter()
            .filter(|file| file.role == FileRole::Config && file.path != self.thconfig)
            .map(|file| file.path.as_path())
    }
}

/// A project with the trees of its configuration and data files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedProject {
    /// The project.
    pub project: Project,
    /// The tree of each configuration and data file, in the order of reading.
    pub trees: Vec<SourceFile>,
    /// The inclusions resolved, in the order of reading.
    pub links: Vec<Link>,
    /// The survey context of each data file, in the order of first reading.
    pub contexts: Vec<FileContext>,
}

/// Error of [`read_project`].
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// The `thconfig` cannot be read.
    #[error("cannot read {}: {source}", path.display())]
    Io {
        /// Path of the `thconfig`.
        path: PathBuf,
        /// Error of the file system.
        source: std::io::Error,
    },
    /// The `thconfig` is not inside the root that bounds the reading ([`Bounds`]).
    #[error("{} is outside {}", path.display(), root.display())]
    Outside {
        /// Path of the `thconfig`.
        path: PathBuf,
        /// The root.
        root: PathBuf,
    },
}

/// Reads the project of a `thconfig`, without the trees of its files. Therion runs in the folder
/// of the `thconfig` (rule S-11).
///
/// # Errors
///
/// [`ReadError::Io`] if the `thconfig` itself cannot be read. A missing included file is not an
/// error: it goes to [`Project::missing`].
pub fn read_project(thconfig: &Path) -> Result<Project, ReadError> {
    read_project_cached(thconfig, &mut ProjectCache::default())
}

/// [`read_project`], bounded to the files inside `root` (rule P-26): an inclusion that leaves
/// `root`, by its path or by a symbolic link, is missing, and the loader tests no path outside
/// `root`. A server that reads the projects of its users gives the root of their repository.
///
/// # Errors
///
/// [`ReadError::Outside`] if the `thconfig` is not inside `root`, [`ReadError::Io`] if `root` or
/// the `thconfig` cannot be read.
pub fn read_project_within(thconfig: &Path, root: &Path) -> Result<Project, ReadError> {
    let bounds = Bounds::new(root)?;
    read_project_cached_within(thconfig, &mut ProjectCache::default(), Some(&bounds))
}

/// The root that bounds the reading of a project (rule P-26): as written, and with its symbolic
/// links resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bounds {
    written: PathBuf,
    canonical: PathBuf,
}

impl Bounds {
    /// The bounds of the folder `root`.
    ///
    /// # Errors
    ///
    /// [`ReadError::Io`] if `root` cannot be read.
    pub fn new(root: &Path) -> Result<Self, ReadError> {
        let canonical = std::fs::canonicalize(root).map_err(|source| ReadError::Io {
            path: root.to_path_buf(),
            source,
        })?;
        Ok(Self {
            written: absolute(root),
            canonical,
        })
    }

    /// Refuses a `thconfig` that is not inside the root.
    fn check_thconfig(&self, thconfig: &Path) -> Result<(), ReadError> {
        let path = normalize(thconfig);
        if self.contains(&path)? {
            return Ok(());
        }
        Err(ReadError::Outside {
            path,
            root: self.written.clone(),
        })
    }

    /// Whether `path` is inside the root as written, both made absolute against the working
    /// folder: no file system access. A relative root (`.`) or a relative path compares the same
    /// way as an absolute one.
    #[must_use]
    pub fn holds(&self, path: &Path) -> bool {
        absolute(path).starts_with(&self.written)
    }

    /// Whether the existing `path` is inside the root, symbolic links resolved.
    fn contains(&self, path: &Path) -> Result<bool, ReadError> {
        if !self.holds(path) {
            return Ok(false);
        }
        let canonical = std::fs::canonicalize(path).map_err(|source| ReadError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(canonical.starts_with(&self.canonical))
    }

    /// Whether `path` is a file inside the root, symbolic links resolved. A path outside the root
    /// as written is refused without any access to the file system.
    #[must_use]
    pub fn holds_file(&self, path: &Path) -> bool {
        self.holds(path)
            && path.is_file()
            && std::fs::canonicalize(path)
                .is_ok_and(|canonical| canonical.starts_with(&self.canonical))
    }
}

/// `path` made absolute against the working folder, then normalized: no file system access.
fn absolute(path: &Path) -> PathBuf {
    normalize(&std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()))
}

/// [`read_project`], with a cache of the data files that several projects share: a repository
/// scan parses each data file once.
///
/// # Errors
///
/// See [`read_project`].
pub fn read_project_cached(
    thconfig: &Path,
    cache: &mut ProjectCache,
) -> Result<Project, ReadError> {
    read_project_cached_within(thconfig, cache, None)
}

/// [`read_project_cached`], bounded to a root if there is one.
pub(crate) fn read_project_cached_within(
    thconfig: &Path,
    cache: &mut ProjectCache,
    bounds: Option<&Bounds>,
) -> Result<Project, ReadError> {
    load_within(thconfig, cache, Keep::Project, bounds).map(|loaded| loaded.project)
}

/// Loads the project of a `thconfig`, with the tree of each configuration and data file that it
/// reads.
///
/// # Errors
///
/// See [`read_project`].
pub fn load_project(thconfig: &Path) -> Result<LoadedProject, ReadError> {
    load_within(thconfig, &mut ProjectCache::default(), Keep::Trees, None)
}

/// [`load_project`], with a cache shared by several projects. With `trees`, the trees hold only
/// the data files that the cache did not know yet, so a set of projects gives each data file
/// once; the configuration files are always given. Without `trees`, the trees stay empty: the
/// links and the contexts are given, without the memory of the trees.
///
/// # Errors
///
/// See [`read_project`].
pub fn load_project_cached(
    thconfig: &Path,
    cache: &mut ProjectCache,
    trees: bool,
) -> Result<LoadedProject, ReadError> {
    let keep = if trees { Keep::Trees } else { Keep::Links };
    load_within(thconfig, cache, keep, None)
}

/// [`load_project_cached`], bounded to a root as [`read_project_within`] is (rule P-26). The
/// bounds serve every project of a repository. A cache belongs to one root.
///
/// # Errors
///
/// See [`read_project_within`].
pub fn load_project_cached_within(
    thconfig: &Path,
    cache: &mut ProjectCache,
    trees: bool,
    bounds: &Bounds,
) -> Result<LoadedProject, ReadError> {
    let keep = if trees { Keep::Trees } else { Keep::Links };
    load_within(thconfig, cache, keep, Some(bounds))
}

/// What the loading of a project keeps of each data file, for the next projects that read it.
#[derive(Debug, Default)]
pub struct ProjectCache {
    summaries: HashMap<PathBuf, Rc<DataSummary>>,
}

/// What the loader needs of a data file: it depends only on the bytes of the file.
#[derive(Debug)]
struct DataSummary {
    events: Vec<Event>,
    occurrences: Vec<Occurrence>,
}

/// A step of the reading of data lines, in the order of the file.
#[derive(Debug, Clone)]
enum Event {
    /// `input`, `import` or `encoding`, with its arguments and its last physical line.
    Read {
        name: String,
        args: Vec<String>,
        line: usize,
        at: Option<Position>,
    },
    /// The start of a `survey` block.
    SurveyStart { id: String, position: Position },
    /// The end of that block.
    SurveyEnd,
}

/// The commands that the loader reads (`input`, `import`, `encoding`) and the `survey` blocks of
/// data nodes, in order. A line of layout code counts too: `thinput` reads it first.
fn summarize(nodes: &[Node], events: &mut Vec<Event>) {
    for node in nodes {
        match node {
            Node::Line(line) => {
                if line.kind == LineKind::Code
                    && let Some(CommandParts { name, args }) = command_parts(&line.line.text)
                {
                    let args = args.into_iter().map(|(arg, _)| arg).collect();
                    push_read(events, &name.0, args, line.line.last, None);
                }
            }
            Node::Command(command) => push_command(events, command),
            Node::Block(block) => {
                push_command(events, &block.open);
                let survey = match block.open.typed {
                    Typed::Survey { id } => block.open.arg(id),
                    _ => None,
                };
                if let Some(name) = survey {
                    events.push(Event::SurveyStart {
                        id: name.text.clone(),
                        position: name.position,
                    });
                }
                summarize(&block.nodes, events);
                if survey.is_some() {
                    events.push(Event::SurveyEnd);
                }
            }
        }
    }
}

fn push_command(events: &mut Vec<Event>, command: &Command) {
    if matches!(command.name.as_str(), "input" | "import" | "encoding") {
        let args = command.args.iter().map(|arg| arg.text.clone()).collect();
        let at = command.args.first().map(|arg| arg.position);
        push_read(events, &command.name, args, command.line.last, at);
    }
}

fn push_read(
    events: &mut Vec<Event>,
    name: &str,
    args: Vec<String>,
    line: usize,
    at: Option<Position>,
) {
    if matches!(name, "input" | "import" | "encoding") {
        events.push(Event::Read {
            name: name.to_owned(),
            args,
            line,
            at,
        });
    }
}

/// What the loading keeps besides the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keep {
    /// The project only.
    Project,
    /// The links and the contexts too.
    Links,
    /// The links, the contexts and the trees too.
    Trees,
}

fn load_within(
    thconfig: &Path,
    cache: &mut ProjectCache,
    keep: Keep,
    bounds: Option<&Bounds>,
) -> Result<LoadedProject, ReadError> {
    if let Some(bounds) = bounds {
        bounds.check_thconfig(thconfig)?;
    }
    let thconfig = normalize(thconfig);
    let bytes = std::fs::read(&thconfig).map_err(|source| ReadError::Io {
        path: thconfig.clone(),
        source,
    })?;
    let base = thconfig
        .parent()
        .map_or_else(PathBuf::new, Path::to_path_buf);
    let mut loader = Loader {
        cache,
        keep_trees: keep == Keep::Trees,
        keep_links: keep != Keep::Project,
        base,
        bounds,
        project: Project {
            thconfig: thconfig.clone(),
            files: Vec::new(),
            missing: Vec::new(),
            shadowing: Vec::new(),
            exports: Vec::new(),
            diagnostics: Vec::new(),
            sources: 0,
            surveys: Vec::new(),
            occurrences: Vec::new(),
        },
        seen: HashSet::new(),
        sources: Vec::new(),
        search_path: Vec::new(),
        surveys: Vec::new(),
        trees: Vec::new(),
        links: Vec::new(),
        contexts: Vec::new(),
    };
    let init = loader.base.join("therion.ini");
    if loader.is_file(&init) {
        loader.add_file(&init, FileRole::Init);
    }
    let mut stack = Vec::new();
    loader.config_file(&thconfig, bytes, &mut stack);
    loader.data_sources();
    loader.project.surveys = survey_tree(&loader.surveys, None);
    Ok(LoadedProject {
        project: loader.project,
        trees: loader.trees,
        links: loader.links,
        contexts: loader.contexts,
    })
}

/// A data source of the configuration, in the order of the configuration.
enum Source {
    /// `source <name>`.
    File {
        name: String,
        file: PathBuf,
        line: usize,
        at: Option<Position>,
    },
    /// A `source` … `endsource` block of a configuration file: data lines.
    Block { file: PathBuf, events: Vec<Event> },
}

/// A survey, before the tree is built: its parent is an index in the same list.
struct FlatSurvey {
    id: String,
    file: PathBuf,
    position: Position,
    parent: Option<usize>,
}

fn survey_tree(surveys: &[FlatSurvey], parent: Option<usize>) -> Vec<SurveyNode> {
    surveys
        .iter()
        .enumerate()
        .filter(|(_, survey)| survey.parent == parent)
        .map(|(index, survey)| SurveyNode {
            id: survey.id.clone(),
            file: survey.file.clone(),
            position: survey.position,
            children: survey_tree(surveys, Some(index)),
        })
        .collect()
}

/// A command as the loader reads it: its name, its arguments and its last physical line, which
/// Therion reports.
struct Read<'a> {
    name: &'a str,
    args: Vec<&'a str>,
    line: usize,
    /// Where the first argument stands.
    at: Option<Position>,
}

/// The command that leads to a file, for its [`Link`].
#[derive(Clone, Copy)]
struct Origin {
    command: &'static str,
    at: Option<Position>,
}

/// `Yes` when the diagnostics of the nodes are already noted: a `source` block of a
/// configuration file gives them in the order of the configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quiet {
    Yes,
    No,
}

struct Loader<'c> {
    cache: &'c mut ProjectCache,
    keep_trees: bool,
    keep_links: bool,
    base: PathBuf,
    /// The root that bounds the reading, if any (rule P-26).
    bounds: Option<&'c Bounds>,
    project: Project,
    seen: HashSet<(PathBuf, FileRole)>,
    sources: Vec<Source>,
    search_path: Vec<PathBuf>,
    surveys: Vec<FlatSurvey>,
    trees: Vec<SourceFile>,
    /// The inclusions resolved; kept with the links only.
    links: Vec<Link>,
    /// The survey context of each data file; kept with the links only.
    contexts: Vec<FileContext>,
}

impl Loader<'_> {
    /// Whether `path` is a file that the loader may read: inside the root, if there is one.
    fn is_file(&self, path: &Path) -> bool {
        self.bounds
            .map_or_else(|| path.is_file(), |bounds| bounds.holds_file(path))
    }

    fn add_file(&mut self, path: &Path, role: FileRole) {
        if self.seen.insert((path.to_path_buf(), role)) {
            self.project.files.push(ProjectFile {
                path: path.to_path_buf(),
                role,
            });
        }
    }

    fn diagnostic(&mut self, file: &Path, line: usize, message: String) {
        self.project.diagnostics.push(Diagnostic {
            file: file.to_path_buf(),
            line,
            message,
        });
    }

    /// Reads a configuration file whose bytes are already loaded.
    fn config_file(&mut self, path: &Path, bytes: Vec<u8>, stack: &mut Vec<PathBuf>) {
        self.add_file(path, FileRole::Config);
        stack.push(path.to_path_buf());
        let tree = parse(path, bytes, FileKind::Config);
        // The tree and the occurrences of the file come before those of the files it loads.
        self.project.occurrences.extend(occurrences(&tree));
        let slot = self.trees.len();
        let folder = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        for node in &tree.nodes {
            match node {
                Node::Line(_) => {}
                Node::Command(command) => {
                    let read = Read {
                        name: &command.name,
                        args: command.args.iter().map(|arg| arg.text.as_str()).collect(),
                        line: command.line.last,
                        at: command.args.first().map(|arg| arg.position),
                    };
                    self.config_command(path, &folder, &read, stack);
                }
                Node::Block(block) => self.config_block(path, block),
            }
        }
        stack.pop();
        if self.keep_trees {
            self.trees.insert(slot, tree);
        }
    }

    fn config_command(
        &mut self,
        path: &Path,
        folder: &Path,
        read: &Read<'_>,
        stack: &mut Vec<PathBuf>,
    ) {
        match read.name {
            "encoding" => self.encoding(path, read),
            "input" => {
                if let Some(name) = self.one_name(path, read) {
                    let origin = Origin {
                        command: "input",
                        at: read.at,
                    };
                    self.config_input(path, read.line, folder, &name, origin, stack);
                }
            }
            "source" => {
                self.project.sources += 1;
                if let Some(name) = self.one_name(path, read) {
                    self.sources.push(Source::File {
                        name,
                        file: path.to_path_buf(),
                        line: read.line,
                        at: read.at,
                    });
                    if !self.search_path.iter().any(|known| known == folder) {
                        self.search_path.push(folder.to_path_buf());
                    }
                }
            }
            "export" => {
                let args: Vec<String> = read.args.iter().map(|arg| (*arg).to_owned()).collect();
                match parse_export(&args, &self.base, path, read.line) {
                    Ok(export) => self.project.exports.push(export),
                    Err(error) => self.diagnostic(path, read.line, error.to_string()),
                }
            }
            _ => {}
        }
    }

    /// A block of a configuration file (rule S-09): a `source` block holds data lines; Therion
    /// reads only the end word of the others.
    fn config_block(&mut self, path: &Path, block: &Block) {
        if block.kind == BlockKind::Source {
            self.project.sources += 1;
            self.source_block(path, &block.nodes);
            let mut events = Vec::new();
            summarize(&block.nodes, &mut events);
            self.sources.push(Source::Block {
                file: path.to_path_buf(),
                events,
            });
        }
        if block.close.is_none() {
            let end = block.kind.end_words()[0];
            self.diagnostic(path, 0, format!("`{end}` is missing"));
        }
    }

    /// The diagnostics of a `source` block, in the order of the configuration; its data lines are
    /// read with the other sources.
    fn source_block(&mut self, path: &Path, nodes: &[Node]) {
        for node in nodes {
            match node {
                Node::Line(_) => {}
                Node::Command(command) => self.source_line(path, command),
                Node::Block(block) => {
                    self.source_line(path, &block.open);
                    self.source_block(path, &block.nodes);
                    if let Some(close) = &block.close {
                        self.source_line(path, close);
                    }
                }
            }
        }
    }

    fn source_line(&mut self, path: &Path, command: &Command) {
        let read = Read {
            name: &command.name,
            args: command.args.iter().map(|arg| arg.text.as_str()).collect(),
            line: command.line.last,
            at: command.args.first().map(|arg| arg.position),
        };
        match read.name {
            "encoding" => self.encoding(path, &read),
            "input" => {
                self.one_name(path, &read);
            }
            _ => {}
        }
    }

    /// The diagnostics of `encoding`; the tree has already changed the encoding (rule S-05).
    fn encoding(&mut self, path: &Path, read: &Read<'_>) {
        match read.args.as_slice() {
            [name] if crate::text::encoding_from_therion_name(name).is_some() => {}
            [name] => self.diagnostic(path, read.line, format!("unknown encoding `{name}`")),
            _ => self.diagnostic(path, read.line, "`encoding` expects one name".to_owned()),
        }
    }

    fn one_name(&mut self, path: &Path, read: &Read<'_>) -> Option<String> {
        if let [name] = read.args.as_slice() {
            Some((*name).to_owned())
        } else {
            let message = format!("`{}` expects one file name", read.name);
            self.diagnostic(path, read.line, message);
            None
        }
    }

    fn config_input(
        &mut self,
        path: &Path,
        line: usize,
        folder: &Path,
        name: &str,
        origin: Origin,
        stack: &mut Vec<PathBuf>,
    ) {
        let folders = [folder.to_path_buf()];
        let Some(found) = self.resolve(path, line, name, &folders, &[""], origin) else {
            return;
        };
        if stack.contains(&found) {
            self.diagnostic(path, line, format!("recursive inclusion of `{name}`"));
            return;
        }
        // A file read once adds nothing the second time: skipping it bounds the work when the
        // inclusions form a diamond.
        if self.seen.contains(&(found.clone(), FileRole::Config)) {
            return;
        }
        match std::fs::read(&found) {
            Ok(bytes) => self.config_file(&found, bytes, stack),
            Err(error) => {
                self.diagnostic(path, line, format!("cannot read `{name}`: {error}"));
            }
        }
    }

    /// Reads the data sources, after the whole configuration (Therion does the same: the
    /// search path is then complete).
    fn data_sources(&mut self) {
        let sources = std::mem::take(&mut self.sources);
        for source in sources {
            let (name, file, line, at) = match source {
                Source::File {
                    name,
                    file,
                    line,
                    at,
                } => (name, file, line, at),
                Source::Block { file, events } => {
                    let mut stack = Vec::new();
                    self.data_events(&file, &events, &mut stack, None, Quiet::Yes);
                    continue;
                }
            };
            let mut folders = vec![self.base.clone()];
            folders.extend(self.search_path.iter().cloned());
            let origin = Origin {
                command: "source",
                at,
            };
            if let Some(found) = self.resolve(&file, line, &name, &folders, &DATA_SUFFIXES, origin)
            {
                let mut stack = Vec::new();
                self.data_file(&found, &mut stack, &file, line, None);
            }
        }
    }

    fn data_file(
        &mut self,
        path: &Path,
        stack: &mut Vec<PathBuf>,
        from: &Path,
        from_line: usize,
        parent: Option<usize>,
    ) {
        // Read once: the files that a data file reaches do not depend on who includes it.
        if self.seen.contains(&(path.to_path_buf(), FileRole::Data)) {
            return;
        }
        let summary = if let Some(summary) = self.cache.summaries.get(path) {
            Rc::clone(summary)
        } else {
            let bytes = match std::fs::read(path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    self.diagnostic(
                        from,
                        from_line,
                        format!("cannot read {}: {error}", path.display()),
                    );
                    return;
                }
            };
            let tree = parse(path, bytes, FileKind::Data);
            let mut events = Vec::new();
            summarize(&tree.nodes, &mut events);
            let summary = Rc::new(DataSummary {
                events,
                occurrences: occurrences(&tree),
            });
            if self.keep_trees {
                self.trees.push(tree);
            }
            self.cache
                .summaries
                .insert(path.to_path_buf(), Rc::clone(&summary));
            summary
        };
        self.add_file(path, FileRole::Data);
        if self.keep_links {
            let surveys = self.survey_path(parent);
            self.contexts.push(FileContext {
                file: path.to_path_buf(),
                surveys,
            });
        }
        // The occurrences of the file come before those of the files it loads.
        self.project
            .occurrences
            .extend(summary.occurrences.iter().cloned());
        stack.push(path.to_path_buf());
        self.data_events(path, &summary.events, stack, parent, Quiet::No);
        stack.pop();
    }

    /// The names of the survey at `index` and of the surveys that hold it, outermost first.
    fn survey_path(&self, mut index: Option<usize>) -> Vec<String> {
        let mut names = Vec::new();
        while let Some(at) = index {
            let Some(survey) = self.surveys.get(at) else {
                break;
            };
            names.push(survey.id.clone());
            index = survey.parent;
        }
        names.reverse();
        names
    }

    fn data_events(
        &mut self,
        path: &Path,
        events: &[Event],
        stack: &mut Vec<PathBuf>,
        parent: Option<usize>,
        quiet: Quiet,
    ) {
        let mut parents = vec![parent];
        for event in events {
            let current = parents.last().copied().flatten();
            match event {
                Event::Read {
                    name,
                    args,
                    line,
                    at,
                } => {
                    let read = Read {
                        name,
                        args: args.iter().map(String::as_str).collect(),
                        line: *line,
                        at: *at,
                    };
                    self.data_command(path, &read, stack, current, quiet);
                }
                Event::SurveyStart { id, position } => {
                    self.surveys.push(FlatSurvey {
                        id: id.clone(),
                        file: path.to_path_buf(),
                        position: *position,
                        parent: current,
                    });
                    parents.push(Some(self.surveys.len() - 1));
                }
                Event::SurveyEnd => {
                    parents.pop();
                }
            }
        }
    }

    fn data_command(
        &mut self,
        path: &Path,
        read: &Read<'_>,
        stack: &mut Vec<PathBuf>,
        parent: Option<usize>,
        quiet: Quiet,
    ) {
        match read.name {
            "encoding" if quiet == Quiet::No => self.encoding(path, read),
            "import" => {
                if let Some(name) = read.args.first() {
                    self.import(path, read.line, name, read.at);
                }
            }
            "input" => {
                let name = match (quiet, read.args.as_slice()) {
                    (Quiet::Yes, [name]) => (*name).to_owned(),
                    (Quiet::Yes, _) => return,
                    (Quiet::No, _) => match self.one_name(path, read) {
                        Some(name) => name,
                        None => return,
                    },
                };
                let folder = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
                let mut folders = vec![folder];
                folders.extend(self.search_path.iter().cloned());
                let origin = Origin {
                    command: "input",
                    at: read.at,
                };
                let Some(found) =
                    self.resolve(path, read.line, &name, &folders, &DATA_SUFFIXES, origin)
                else {
                    return;
                };
                if stack.contains(&found) {
                    self.diagnostic(path, read.line, format!("recursive inclusion of `{name}`"));
                } else {
                    self.data_file(&found, stack, path, read.line, parent);
                }
            }
            _ => {}
        }
    }

    /// `import <name>`: a file relative to the folder of the file that holds the command
    /// (`thimport::set_file_name`), without suffix nor search path.
    fn import(&mut self, file: &Path, line: usize, name: &str, at: Option<Position>) {
        let folder = file.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        let origin = Origin {
            command: "import",
            at,
        };
        if let Some(found) = self.resolve(file, line, name, &[folder], &[""], origin) {
            self.add_file(&found, FileRole::Import);
        }
    }

    /// Finds `name` in `folders`, with each suffix in turn, and notes the link; notes a missing
    /// inclusion if no candidate is a file.
    fn resolve(
        &mut self,
        file: &Path,
        line: usize,
        name: &str,
        folders: &[PathBuf],
        suffixes: &[&'static str],
        origin: Origin,
    ) -> Option<PathBuf> {
        let mut tried = Vec::new();
        let mut outside = false;
        for folder in folders {
            for suffix in suffixes {
                let candidate = normalize(&folder.join(format!("{name}{suffix}")));
                // Outside the root, the loader does not even test the path: whether a file of
                // the machine exists stays unknown to the author of the project.
                if self.bounds.is_some_and(|bounds| !bounds.holds(&candidate)) {
                    outside = true;
                    continue;
                }
                if self.is_file(&candidate) {
                    for path in tried {
                        if !self.project.shadowing.contains(&path) {
                            self.project.shadowing.push(path);
                        }
                    }
                    if self.keep_links {
                        self.links.push(Link {
                            file: file.to_path_buf(),
                            command: origin.command,
                            position: origin.at,
                            name: name.to_owned(),
                            target: candidate.clone(),
                            folder: folder.clone(),
                            suffix,
                            folders: folders.to_vec(),
                            suffixes: suffixes.to_vec(),
                        });
                    }
                    return Some(candidate);
                }
                if !tried.contains(&candidate) {
                    tried.push(candidate);
                }
            }
        }
        // Only when every candidate leaves the root: a bare name that is simply absent from the
        // folders inside the root is a plain missing inclusion.
        if outside && tried.is_empty() {
            self.diagnostic(file, line, format!("`{name}` is outside the repository"));
        }
        self.project.missing.push(MissingInclude {
            file: file.to_path_buf(),
            line,
            name: name.to_owned(),
            tried,
        });
        None
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests fail loudly")]

    use super::{
        FileRole, ProjectCache, load_project, read_project, read_project_cached,
        read_project_within,
    };
    use crate::export::ExportKind;
    use crate::occurrences::OccurrenceKind;
    use std::path::{Path, PathBuf};

    /// A temporary tree of files, removed on drop.
    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let root =
                std::env::temp_dir().join(format!("thkit-parser-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            for (path, text) in files {
                let path = root.join(path);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
            Self(root)
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.0.join(relative)
        }

        fn relative(&self, paths: impl IntoIterator<Item = PathBuf>) -> Vec<String> {
            paths
                .into_iter()
                .map(|path| crate::paths::relative_to(&path, &self.0))
                .collect()
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn follows_source_and_input_with_suffixes() {
        let tree = Tree::new(
            "follows",
            &[
                ("c/thconfig", "encoding utf-8\nsource cave ### comment\n"),
                (
                    "c/cave.th",
                    "survey cave\n  input data/a\n  input ../shared/b.th2\nendsurvey\n",
                ),
                (
                    "c/data/a.th",
                    "# input never.th\nimport ../survex/a.3d -surveys use\n",
                ),
                ("c/survex/a.3d", ""),
                ("c/therion.ini", "encoding-default utf-8\n"),
                ("shared/b.th2", "encoding iso8859-2\n"),
            ],
        );
        let project = read_project(&tree.path("c/thconfig")).unwrap();
        assert_eq!(
            tree.relative(project.files.iter().map(|file| file.path.clone())),
            [
                "c/therion.ini",
                "c/thconfig",
                "c/cave.th",
                "c/data/a.th",
                "c/survex/a.3d",
                "shared/b.th2"
            ]
        );
        assert_eq!(project.files[0].role, FileRole::Init);
        assert_eq!(project.files[2].role, FileRole::Data);
        assert_eq!(project.files[4].role, FileRole::Import);
        assert!(project.missing.is_empty(), "{:?}", project.missing);
        assert!(project.diagnostics.is_empty(), "{:?}", project.diagnostics);
    }

    #[test]
    fn a_root_bounds_the_reading_without_testing_the_paths_outside() {
        let tree = Tree::new(
            "within",
            &[
                ("outside/secret.th", "survey secret\nendsurvey\n"),
                (
                    "depot/c/thconfig",
                    "source /etc/hostname\nsource ../../outside/secret\nsource cave\n",
                ),
                ("depot/c/cave.th", "input ../shared/b.th2\ninput link\n"),
                ("depot/shared/b.th2", ""),
            ],
        );
        #[cfg(unix)]
        std::os::unix::fs::symlink(tree.path("outside/secret.th"), tree.path("depot/c/link.th"))
            .unwrap();
        let project =
            read_project_within(&tree.path("depot/c/thconfig"), &tree.path("depot")).unwrap();
        assert_eq!(
            tree.relative(project.files.iter().map(|file| file.path.clone())),
            ["depot/c/thconfig", "depot/c/cave.th", "depot/shared/b.th2"]
        );
        let missing: Vec<&str> = project.missing.iter().map(|m| m.name.as_str()).collect();
        // Without symbolic links, `link.th` is simply absent: missing too.
        assert_eq!(missing, ["/etc/hostname", "../../outside/secret", "link"]);
        // Neither path outside the root was tried: no oracle of existence.
        assert_eq!(project.missing[0].tried, Vec::<PathBuf>::new());
        assert_eq!(project.missing[1].tried, Vec::<PathBuf>::new());
        let messages: Vec<&str> = project
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(
            messages,
            [
                "`/etc/hostname` is outside the repository",
                "`../../outside/secret` is outside the repository"
            ]
        );
        assert_eq!(project.surveys, []);

        // Without a root, the same project reads the file outside.
        let project = read_project(&tree.path("depot/c/thconfig")).unwrap();
        assert!(
            project
                .files
                .iter()
                .any(|file| file.path.ends_with("outside/secret.th"))
        );
    }

    #[test]
    fn a_relative_root_bounds_the_reading_too() {
        let tree = Tree::new(
            "within-relative",
            &[
                (
                    "depot/thconfig",
                    "source /etc/hostname\nsource ../outside\nsource cave\n",
                ),
                ("depot/cave.th", ""),
                ("outside.th", ""),
            ],
        );
        // The same root, written relative to the working folder of the test, which it does not
        // change: the tests of the process run at the same time.
        let here = std::env::current_dir().unwrap();
        let up = here.components().count() - 1;
        let target = tree.path("depot");
        let relative: PathBuf = std::iter::repeat_n(Path::new(".."), up)
            .chain(
                target
                    .components()
                    .skip(1)
                    .map(|part| Path::new(part.as_os_str())),
            )
            .collect();
        assert_eq!(super::absolute(&relative), super::absolute(&target));
        for thconfig in [relative.join("thconfig"), target.join("thconfig")] {
            let project = read_project_within(&thconfig, &relative).unwrap();
            let missing: Vec<&str> = project.missing.iter().map(|m| m.name.as_str()).collect();
            assert_eq!(missing, ["/etc/hostname", "../outside"]);
            assert_eq!(project.missing[0].tried, Vec::<PathBuf>::new());
            assert_eq!(project.missing[1].tried, Vec::<PathBuf>::new());
            assert_eq!(project.files.len(), 2);
        }
    }

    #[test]
    fn a_bare_name_absent_inside_the_root_is_only_missing() {
        let tree = Tree::new(
            "within-bare",
            &[("depot/c/thconfig", "input ../../search.thc\nsource cave\n")],
        );
        let project =
            read_project_within(&tree.path("depot/c/thconfig"), &tree.path("depot")).unwrap();
        let messages: Vec<&str> = project
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(messages, ["`../../search.thc` is outside the repository"]);
        assert_eq!(project.missing[1].name, "cave");
    }

    #[test]
    fn a_thconfig_outside_the_root_is_refused() {
        let tree = Tree::new(
            "within-refused",
            &[("depot/a", ""), ("other/thconfig", "source x\n")],
        );
        assert!(matches!(
            read_project_within(&tree.path("other/thconfig"), &tree.path("depot")),
            Err(super::ReadError::Outside { .. })
        ));
        assert!(matches!(
            read_project_within(&tree.path("depot/../other/thconfig"), &tree.path("depot")),
            Err(super::ReadError::Outside { .. })
        ));
    }

    #[test]
    fn resolves_config_inputs_outside_the_folder_and_their_sources_by_search_path() {
        let tree = Tree::new(
            "search",
            &[
                ("z/c/thconfig", "input ../../layout.thconfig\nsource c.th\n"),
                ("z/c/c.th", "input common\n"),
                (
                    "layout.thconfig",
                    "source lib/defs.th\nexport map -o all.pdf\n",
                ),
                ("lib/defs.th", ""),
                ("common.th", ""),
            ],
        );
        let project = read_project(&tree.path("z/c/thconfig")).unwrap();
        // `lib/defs.th` is found through the search path (folder of layout.thconfig); so is
        // `common.th`, included from z/c/c.th.
        assert_eq!(
            tree.relative(project.files.iter().map(|file| file.path.clone())),
            [
                "z/c/thconfig",
                "layout.thconfig",
                "lib/defs.th",
                "z/c/c.th",
                "common.th"
            ]
        );
        assert_eq!(
            tree.relative(project.config_inputs().map(Path::to_path_buf)),
            ["layout.thconfig"]
        );
        // Creating z/c/common.th would make Therion read it instead of common.th.
        assert!(
            project.shadowing.contains(&tree.path("z/c/common.th")),
            "{:?}",
            project.shadowing
        );
        // The output is relative to the folder of the thconfig, where Therion runs.
        assert_eq!(
            tree.relative([project.exports[0].output.clone()]),
            ["z/c/all.pdf"]
        );
    }

    #[test]
    fn skips_blocks_and_reads_inline_sources() {
        let tree = Tree::new(
            "blocks",
            &[
                (
                    "thconfig",
                    "layout l\n  input not-a-file\n  code metapost\n  endcode\nendlayout\n\
                     source\n  input inline\n  survey s\n  endsurvey\nendsource\n\
                     comment\n source x.th\nendcomment\nexport model -fmt survex\n",
                ),
                ("inline.th", ""),
            ],
        );
        let project = read_project(&tree.path("thconfig")).unwrap();
        assert_eq!(
            tree.relative(project.files.iter().map(|file| file.path.clone())),
            ["thconfig", "inline.th"]
        );
        assert!(project.missing.is_empty(), "{:?}", project.missing);
        assert_eq!(project.exports.len(), 1);
        assert_eq!(project.exports[0].kind, ExportKind::Model);
        assert_eq!(
            tree.relative([project.exports[0].output.clone()]),
            ["cave.3d"]
        );
    }

    #[test]
    fn notes_missing_inclusions_and_recursions() {
        let tree = Tree::new(
            "missing",
            &[
                ("thconfig", "source a.th\nsource gone\nexport plan\n"),
                ("a.th", "input b\ninput a b\n"),
                ("b.th", "input a.th\n"),
            ],
        );
        let project = read_project(&tree.path("thconfig")).unwrap();
        assert_eq!(project.missing.len(), 1);
        let missing = &project.missing[0];
        assert_eq!((missing.name.as_str(), missing.line), ("gone", 2));
        assert_eq!(
            tree.relative(missing.tried.clone()),
            ["gone", "gone.th", "gone.th2"]
        );
        let messages: Vec<_> = project
            .diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.line, diagnostic.message.as_str()))
            .collect();
        assert_eq!(
            messages,
            [
                (3, "unknown export type `plan`"),
                (1, "recursive inclusion of `a.th`"),
                (2, "`input` expects one file name"),
            ]
        );
    }

    #[test]
    fn an_unknown_encoding_goes_back_to_utf_8() {
        let tree = Tree::new(
            "encoding",
            &[
                ("thconfig", "source a.th\n"),
                (
                    "a.th",
                    "encoding iso8859-2\nencoding klingon\ninput \u{e9}t\u{e9}.th\n",
                ),
                ("\u{e9}t\u{e9}.th", ""),
            ],
        );
        let project = read_project(&tree.path("thconfig")).unwrap();
        assert_eq!(project.files.len(), 3, "{:?}", project.missing);
        assert_eq!(project.diagnostics[0].message, "unknown encoding `klingon`");
    }

    #[test]
    fn reads_a_diamond_of_inclusions_once() {
        // Twenty levels of two inclusions each: 2^20 readings without the guard.
        let mut files = vec![("thconfig".to_owned(), "source l0.th\n".to_owned())];
        for level in 0..20 {
            let next = level + 1;
            files.push((
                format!("l{level}.th"),
                format!("input l{next}\ninput l{next}\n"),
            ));
        }
        files.push(("l20.th".to_owned(), String::new()));
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str()))
            .collect();
        let tree = Tree::new("diamond", &files);
        let project = read_project(&tree.path("thconfig")).unwrap();
        assert_eq!(project.files.len(), 22);
        assert_eq!(project.diagnostics, []);
    }

    #[test]
    fn reads_import_and_input_in_a_source_block() {
        let tree = Tree::new(
            "block",
            &[
                (
                    "thconfig",
                    "source\n  input a\n  import s/a.3d\nendsource\n",
                ),
                ("a.th", ""),
                ("s/a.3d", ""),
            ],
        );
        let project = read_project(&tree.path("thconfig")).unwrap();
        let files: Vec<_> = project.files.iter().map(|file| file.path.clone()).collect();
        assert_eq!(tree.relative(files), ["thconfig", "a.th", "s/a.3d"]);
        assert_eq!(project.files[2].role, FileRole::Import);
    }

    #[test]
    fn notes_a_recursion_between_configuration_files() {
        let tree = Tree::new(
            "config-loop",
            &[
                ("thconfig", "input layout.thconfig\nsource a.th\n"),
                ("layout.thconfig", "input thconfig\n"),
                ("a.th", ""),
            ],
        );
        let project = read_project(&tree.path("thconfig")).unwrap();
        let files: Vec<_> = project.files.iter().map(|file| file.path.clone()).collect();
        assert_eq!(
            tree.relative(files),
            ["thconfig", "layout.thconfig", "a.th"]
        );
        let messages: Vec<_> = project
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(messages, ["recursive inclusion of `thconfig`"]);
    }

    #[test]
    fn fails_only_on_an_unreadable_thconfig() {
        let error = read_project(Path::new("/nonexistent/thconfig")).unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("cannot read /nonexistent/thconfig")
        );
    }

    /// The names of a survey tree, with their depth, in the order of reading.
    fn survey_names(nodes: &[super::SurveyNode], depth: usize, out: &mut Vec<String>) {
        for node in nodes {
            out.push(format!("{}{}", "  ".repeat(depth), node.id));
            survey_names(&node.children, depth + 1, out);
        }
    }

    #[test]
    fn builds_the_survey_tree_across_files() {
        let tree = Tree::new(
            "surveys",
            &[
                (
                    "thconfig",
                    "source main.th
source
  survey inline
    input part
  endsurvey
\
                     endsource
source other.th
",
                ),
                (
                    "main.th",
                    "survey main
  survey a
  endsurvey
  input sub/b.th
endsurvey
",
                ),
                (
                    "sub/b.th",
                    "survey b
  centreline
  endcentreline
endsurvey
",
                ),
                (
                    "part.th",
                    "survey part
endsurvey
",
                ),
                (
                    "other.th",
                    "survey other
endsurvey
",
                ),
            ],
        );
        let loaded = load_project(&tree.path("thconfig")).unwrap();
        let project = &loaded.project;
        let mut names = Vec::new();
        survey_names(&project.surveys, 0, &mut names);
        assert_eq!(names, ["main", "  a", "  b", "inline", "  part", "other"]);
        let b = &project.surveys[0].children[1];
        assert_eq!(tree.relative([b.file.clone()]), ["sub/b.th"]);
        assert_eq!((b.position.line, b.position.column), (1, 8));
        let contexts: Vec<(Vec<String>, Vec<String>)> = loaded
            .contexts
            .iter()
            .map(|context| {
                (
                    tree.relative([context.file.clone()]),
                    context.surveys.clone(),
                )
            })
            .collect();
        assert!(read_project(&tree.path("thconfig")).is_ok());
        assert_eq!(
            contexts,
            [
                (vec!["main.th".to_owned()], vec![]),
                (vec!["sub/b.th".to_owned()], vec!["main".to_owned()]),
                (vec!["part.th".to_owned()], vec!["inline".to_owned()]),
                (vec!["other.th".to_owned()], vec![]),
            ]
        );
        let links: Vec<String> = loaded
            .links
            .iter()
            .map(|link| {
                let at = link.position.map(|at| (at.line, at.column));
                format!("{} {}{} {at:?}", link.command, link.name, link.suffix)
            })
            .collect();
        assert_eq!(
            links,
            [
                "source main.th Some((1, 8))",
                "input sub/b.th Some((4, 9))",
                "input part.th Some((4, 11))",
                "source other.th Some((7, 8))",
            ]
        );
    }

    #[test]
    fn lists_the_occurrences_of_names_and_paths() {
        let tree = Tree::new(
            "occurrences",
            &[
                (
                    "thconfig",
                    "source cave.th
select cave
export map -o cave.pdf
",
                ),
                (
                    "cave.th",
                    "survey cave -entrance 1
  equate 1@a 2@b
  scrap s1 -sketch s.jpg 0 0
  \
                     endscrap
endsurvey
",
                ),
            ],
        );
        let project = read_project(&tree.path("thconfig")).unwrap();
        let found: Vec<(OccurrenceKind, &str)> = project
            .occurrences
            .iter()
            .map(|occurrence| (occurrence.kind, occurrence.text.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (OccurrenceKind::Path, "cave.th"),
                (OccurrenceKind::ObjectReference, "cave"),
                (OccurrenceKind::Path, "cave.pdf"),
                (OccurrenceKind::SurveyDefinition, "cave"),
                (OccurrenceKind::StationReference, "1"),
                (OccurrenceKind::StationReference, "1@a"),
                (OccurrenceKind::StationReference, "2@b"),
                (OccurrenceKind::ScrapDefinition, "s1"),
                (OccurrenceKind::Path, "s.jpg"),
            ]
        );
    }

    #[test]
    fn gives_the_occurrences_of_a_file_before_those_of_its_inputs() {
        let tree = Tree::new(
            "occurrence-order",
            &[
                ("thconfig", "source a.th\n"),
                ("a.th", "survey a\n  input b\n  equate 1@b 2\nendsurvey\n"),
                ("b.th", "survey b\nendsurvey\n"),
            ],
        );
        let project = read_project(&tree.path("thconfig")).unwrap();
        let found: Vec<&str> = project
            .occurrences
            .iter()
            .map(|occurrence| occurrence.text.as_str())
            .collect();
        assert_eq!(found, ["a.th", "a", "b", "1@b", "2", "b"]);
    }

    #[test]
    fn loads_the_trees_and_gives_the_same_project_with_a_cache() {
        let tree = Tree::new(
            "trees",
            &[
                (
                    "thconfig",
                    "source a.th
",
                ),
                (
                    "second/thconfig",
                    "source ../a.th
",
                ),
                (
                    "a.th",
                    "encoding latin1
input b
",
                ),
                (
                    "b.th",
                    "survey b
endsurvey
",
                ),
            ],
        );
        let loaded = load_project(&tree.path("thconfig")).unwrap();
        let paths: Vec<_> = loaded.trees.iter().map(|file| file.path.clone()).collect();
        assert_eq!(tree.relative(paths), ["thconfig", "a.th", "b.th"]);
        for file in &loaded.trees {
            assert_eq!(file.write(), std::fs::read(&file.path).unwrap());
        }
        assert_eq!(
            loaded.project,
            read_project(&tree.path("thconfig")).unwrap()
        );

        let mut cache = ProjectCache::default();
        for thconfig in ["thconfig", "second/thconfig", "thconfig"] {
            let cached = read_project_cached(&tree.path(thconfig), &mut cache).unwrap();
            assert_eq!(cached, read_project(&tree.path(thconfig)).unwrap());
        }
    }

    #[test]
    fn follows_input_and_encoding_in_layout_code_of_a_data_file() {
        let tree = Tree::new(
            "layout-code",
            &[
                (
                    "thconfig",
                    "source a.th
",
                ),
                (
                    "a.th",
                    "layout l
  code metapost
  input b
  import c.3d
endlayout
",
                ),
                ("b.th", ""),
                ("c.3d", ""),
            ],
        );
        let project = read_project(&tree.path("thconfig")).unwrap();
        let files: Vec<_> = project.files.iter().map(|file| file.path.clone()).collect();
        assert_eq!(tree.relative(files), ["thconfig", "a.th", "b.th", "c.3d"]);
    }
}
