//! Minimal reader of a Therion project: the files that a `thconfig` reaches, the inclusions that
//! it cannot find, and its exports (rules S-06 to S-15).
//!
//! The reader follows only `encoding`, `input`, `source` and `export`. The structural parser of
//! issue #5 replaces it in this crate, with the same results.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::export::{Export, parse_export};
use crate::paths::normalize;
use crate::text::{LineReader, split_args, split_word};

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
}

/// Reads the project of a `thconfig`. Therion runs in the folder of the `thconfig` (rule S-11).
///
/// # Errors
///
/// [`ReadError::Io`] if the `thconfig` itself cannot be read. A missing included file is not an
/// error: it goes to [`Project::missing`].
pub fn read_project(thconfig: &Path) -> Result<Project, ReadError> {
    let thconfig = normalize(thconfig);
    let bytes = std::fs::read(&thconfig).map_err(|source| ReadError::Io {
        path: thconfig.clone(),
        source,
    })?;
    let base = thconfig
        .parent()
        .map_or_else(PathBuf::new, Path::to_path_buf);
    let mut reader = Reader {
        base,
        project: Project {
            thconfig: thconfig.clone(),
            files: Vec::new(),
            missing: Vec::new(),
            shadowing: Vec::new(),
            exports: Vec::new(),
            diagnostics: Vec::new(),
            sources: 0,
        },
        seen: HashSet::new(),
        sources: Vec::new(),
        search_path: Vec::new(),
    };
    let init = reader.base.join("therion.ini");
    if init.is_file() {
        reader.add_file(&init, FileRole::Init);
    }
    let mut stack = Vec::new();
    reader.config_file(&thconfig, &bytes, &mut stack);
    reader.data_sources();
    Ok(reader.project)
}

/// A data source of the configuration, in the order of the configuration.
enum Source {
    /// `source <name>`.
    File {
        name: String,
        file: PathBuf,
        line: usize,
    },
    /// An `input` inside a `source` … `endsource` block of a configuration file.
    BlockInput {
        name: String,
        file: PathBuf,
        line: usize,
    },
    /// An `import` inside a `source` … `endsource` block of a configuration file.
    BlockImport {
        name: String,
        file: PathBuf,
        line: usize,
    },
}

/// Block of a configuration file (rule S-09).
enum Block {
    /// Outside any block: Therion reads every command.
    None,
    /// `source` … `endsource`: data lines.
    Source,
    /// `layout`, `lookup`, `comment`: Therion reads only the end word.
    Other(&'static str),
}

struct Reader {
    base: PathBuf,
    project: Project,
    seen: HashSet<(PathBuf, FileRole)>,
    sources: Vec<Source>,
    search_path: Vec<PathBuf>,
}

impl Reader {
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
    fn config_file(&mut self, path: &Path, bytes: &[u8], stack: &mut Vec<PathBuf>) {
        self.add_file(path, FileRole::Config);
        stack.push(path.to_path_buf());
        let folder = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        let mut lines = LineReader::new(bytes);
        let mut block = Block::None;
        while let Some(line) = lines.next() {
            let (command, rest) = split_word(&line.text);
            if let Block::Other(end) = block {
                if command == end {
                    block = Block::None;
                }
                continue;
            }
            if command.starts_with('#') {
                continue;
            }
            let args = split_args(rest);
            match (command, &block) {
                ("encoding", _) => self.encoding(&mut lines, path, line.number, &args),
                ("endsource", Block::Source) => block = Block::None,
                ("import", Block::Source) => {
                    if let Some(name) = args.first() {
                        self.sources.push(Source::BlockImport {
                            name: name.clone(),
                            file: path.to_path_buf(),
                            line: line.number,
                        });
                    }
                }
                ("input", Block::Source) => {
                    if let Some(name) = self.one_name(path, line.number, "input", &args) {
                        self.sources.push(Source::BlockInput {
                            name,
                            file: path.to_path_buf(),
                            line: line.number,
                        });
                    }
                }
                ("input", Block::None) => {
                    if let Some(name) = self.one_name(path, line.number, "input", &args) {
                        self.config_input(path, line.number, &folder, &name, stack);
                    }
                }
                ("source", Block::None) if args.is_empty() => {
                    self.project.sources += 1;
                    block = Block::Source;
                }
                ("source", Block::None) => {
                    self.project.sources += 1;
                    if let Some(name) = self.one_name(path, line.number, "source", &args) {
                        self.sources.push(Source::File {
                            name,
                            file: path.to_path_buf(),
                            line: line.number,
                        });
                        if !self.search_path.contains(&folder) {
                            self.search_path.push(folder.clone());
                        }
                    }
                }
                ("export", Block::None) => {
                    match parse_export(&args, &self.base, path, line.number) {
                        Ok(export) => self.project.exports.push(export),
                        Err(error) => self.diagnostic(path, line.number, error.to_string()),
                    }
                }
                ("layout", Block::None) => block = Block::Other("endlayout"),
                ("lookup", Block::None) => block = Block::Other("endlookup"),
                ("comment", Block::None) => block = Block::Other("endcomment"),
                _ => {}
            }
        }
        match block {
            Block::None => {}
            Block::Source => self.diagnostic(path, 0, "`endsource` is missing".to_owned()),
            Block::Other(end) => self.diagnostic(path, 0, format!("`{end}` is missing")),
        }
        stack.pop();
    }

    fn encoding(&mut self, lines: &mut LineReader<'_>, path: &Path, line: usize, args: &[String]) {
        match args {
            [name] if lines.set_encoding(name) => {}
            [name] => {
                // Therion goes back to UTF-8 (`thinput.cxx`, rule S-05).
                lines.set_encoding("utf-8");
                self.diagnostic(path, line, format!("unknown encoding `{name}`"));
            }
            _ => self.diagnostic(path, line, "`encoding` expects one name".to_owned()),
        }
    }

    fn one_name(
        &mut self,
        path: &Path,
        line: usize,
        command: &str,
        args: &[String],
    ) -> Option<String> {
        if let [name] = args {
            Some(name.clone())
        } else {
            self.diagnostic(path, line, format!("`{command}` expects one file name"));
            None
        }
    }

    fn config_input(
        &mut self,
        path: &Path,
        line: usize,
        folder: &Path,
        name: &str,
        stack: &mut Vec<PathBuf>,
    ) {
        let Some(found) = self.resolve(path, line, name, &[folder.to_path_buf()], &[""]) else {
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
            Ok(bytes) => self.config_file(&found, &bytes, stack),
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
            let (name, file, line, first) = match source {
                Source::File { name, file, line } => (name, file, line, self.base.clone()),
                Source::BlockInput { name, file, line } => {
                    let folder = file.parent().map_or_else(PathBuf::new, Path::to_path_buf);
                    (name, file, line, folder)
                }
                Source::BlockImport { name, file, line } => {
                    self.import(&file, line, &name);
                    continue;
                }
            };
            let mut folders = vec![first];
            folders.extend(self.search_path.iter().cloned());
            if let Some(found) = self.resolve(&file, line, &name, &folders, &DATA_SUFFIXES) {
                let mut stack = Vec::new();
                self.data_file(&found, &mut stack, &file, line);
            }
        }
    }

    fn data_file(&mut self, path: &Path, stack: &mut Vec<PathBuf>, from: &Path, from_line: usize) {
        // Read once: the files that a data file reaches do not depend on who includes it.
        if self.seen.contains(&(path.to_path_buf(), FileRole::Data)) {
            return;
        }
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
        self.add_file(path, FileRole::Data);
        stack.push(path.to_path_buf());
        let folder = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        let mut lines = LineReader::new(&bytes);
        while let Some(line) = lines.next() {
            let (command, rest) = split_word(&line.text);
            match command {
                "encoding" => {
                    let args = split_args(rest);
                    self.encoding(&mut lines, path, line.number, &args);
                }
                "import" => {
                    if let Some(name) = split_args(rest).first() {
                        self.import(path, line.number, name);
                    }
                }
                "input" => {
                    let args = split_args(rest);
                    let Some(name) = self.one_name(path, line.number, "input", &args) else {
                        continue;
                    };
                    let mut folders = vec![folder.clone()];
                    folders.extend(self.search_path.iter().cloned());
                    let Some(found) =
                        self.resolve(path, line.number, &name, &folders, &DATA_SUFFIXES)
                    else {
                        continue;
                    };
                    if stack.contains(&found) {
                        self.diagnostic(
                            path,
                            line.number,
                            format!("recursive inclusion of `{name}`"),
                        );
                    } else {
                        self.data_file(&found, stack, path, line.number);
                    }
                }
                _ => {}
            }
        }
        stack.pop();
    }

    /// `import <name>`: a file relative to the folder of the file that holds the command
    /// (`thimport::set_file_name`), without suffix nor search path.
    fn import(&mut self, file: &Path, line: usize, name: &str) {
        let folder = file.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        if let Some(found) = self.resolve(file, line, name, &[folder], &[""]) {
            self.add_file(&found, FileRole::Import);
        }
    }

    /// Finds `name` in `folders`, with each suffix in turn; notes a missing inclusion if no
    /// candidate is a file.
    fn resolve(
        &mut self,
        file: &Path,
        line: usize,
        name: &str,
        folders: &[PathBuf],
        suffixes: &[&str],
    ) -> Option<PathBuf> {
        let mut tried = Vec::new();
        for folder in folders {
            for suffix in suffixes {
                let candidate = normalize(&folder.join(format!("{name}{suffix}")));
                if candidate.is_file() {
                    for path in tried {
                        if !self.project.shadowing.contains(&path) {
                            self.project.shadowing.push(path);
                        }
                    }
                    return Some(candidate);
                }
                if !tried.contains(&candidate) {
                    tried.push(candidate);
                }
            }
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

    use super::{FileRole, read_project};
    use crate::export::ExportKind;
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
}
