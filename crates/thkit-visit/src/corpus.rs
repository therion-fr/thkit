//! The corpus: projects loaded together, and the files that they read (rule V-01 of
//! `docs/specs/spec-visiteurs.md`). The corpus keeps no tree: a traversal parses each file when
//! it visits it, so the memory stays that of the projects.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::path::{Path, PathBuf};

use thkit_parser::tree::{FileKind, SourceFile, parse};
use thkit_parser::{
    Bounds, FileRole, Link, Project, ProjectCache, ReadError, Repository, ScanError,
    load_project_cached, load_project_cached_within, scan_repository, scan_repository_within,
};

/// Error of the loading of a corpus, or of the reading of one of its files.
#[derive(Debug, thiserror::Error)]
pub enum CorpusError {
    /// The repository cannot be scanned.
    #[error(transparent)]
    Scan(#[from] ScanError),
    /// A `thconfig` cannot be read.
    #[error(transparent)]
    Read(#[from] ReadError),
    /// A file is not in the corpus.
    #[error("{0} is not a file of the corpus")]
    Unknown(String),
    /// A file of the corpus cannot be read.
    #[error("cannot read {path}: {source}")]
    Io {
        /// The file.
        path: String,
        /// The error of the file system.
        source: std::io::Error,
    },
}

/// A file that the projects read: a configuration or a data file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorpusFile {
    /// Its path.
    pub path: PathBuf,
    /// Its kind.
    pub kind: FileKind,
}

/// Projects loaded together, with the files that they read.
#[derive(Debug)]
pub struct Corpus {
    /// The folder that holds the files: paths are written relative to it in messages, and the
    /// comparator copies it.
    pub root: PathBuf,
    /// The projects, in the order of loading.
    pub projects: Vec<Project>,
    /// The configuration and data files, once each, in the order of first reading.
    pub files: Vec<CorpusFile>,
    /// The inclusions resolved by every project, each once.
    pub links: Vec<Link>,
    /// The root that bounds the reading, if any (rule P-26 of `docs/specs/spec-parseur.md`).
    bounds: Option<Bounds>,
    contexts: HashMap<PathBuf, Vec<String>>,
    index: HashMap<PathBuf, usize>,
}

impl Corpus {
    /// Loads the projects of the given `thconfig` files.
    ///
    /// # Errors
    ///
    /// [`CorpusError::Read`] if a `thconfig` cannot be read.
    pub fn load(root: &Path, thconfigs: &[PathBuf]) -> Result<Self, CorpusError> {
        Self::load_bounded(root, thconfigs, None)
    }

    fn load_bounded(
        root: &Path,
        thconfigs: &[PathBuf],
        bounds: Option<Bounds>,
    ) -> Result<Self, CorpusError> {
        let root = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
        let mut corpus = Self {
            root: thkit_parser::paths::normalize(&root),
            projects: Vec::new(),
            files: Vec::new(),
            links: Vec::new(),
            bounds,
            contexts: HashMap::new(),
            index: HashMap::new(),
        };
        let mut cache = ProjectCache::default();
        // The links kept, by their hash: each link once, without a copy.
        let mut by_hash: HashMap<u64, Vec<usize>> = HashMap::new();
        for thconfig in thconfigs {
            let loaded = match &corpus.bounds {
                Some(bounds) => load_project_cached_within(thconfig, &mut cache, false, bounds)?,
                None => load_project_cached(thconfig, &mut cache, false)?,
            };
            for file in &loaded.project.files {
                let kind = match file.role {
                    FileRole::Config => FileKind::Config,
                    FileRole::Data => FileKind::Data,
                    _ => continue,
                };
                if !corpus.index.contains_key(&file.path) {
                    corpus.index.insert(file.path.clone(), corpus.files.len());
                    corpus.files.push(CorpusFile {
                        path: file.path.clone(),
                        kind,
                    });
                }
            }
            for link in loaded.links {
                let mut hasher = DefaultHasher::new();
                link.hash(&mut hasher);
                let kept = by_hash.entry(hasher.finish()).or_default();
                if !kept.iter().any(|&index| corpus.links[index] == link) {
                    kept.push(corpus.links.len());
                    corpus.links.push(link);
                }
            }
            for context in loaded.contexts {
                corpus
                    .contexts
                    .entry(context.file)
                    .or_insert(context.surveys);
            }
            corpus.projects.push(loaded.project);
        }
        Ok(corpus)
    }

    /// Loads every project of a repository (rule S-16 of `docs/specs/spec-outil-socle.md`).
    ///
    /// # Errors
    ///
    /// [`CorpusError::Scan`] if the repository cannot be listed, [`CorpusError::Read`] if a
    /// `thconfig` cannot be read.
    pub fn from_repository(root: &Path, exclude: &[PathBuf]) -> Result<Self, CorpusError> {
        let repository = scan_repository(root, exclude)?;
        Self::load_bounded(&repository.root, &thconfigs(&repository), None)
    }

    /// [`Corpus::from_repository`], bounded to the files inside `root` (rule P-26 of
    /// `docs/specs/spec-parseur.md`): the corpus holds no file outside `root`, and nothing tells
    /// whether such a file exists. A server that reads the repositories of its users calls this
    /// function.
    ///
    /// # Errors
    ///
    /// See [`Corpus::from_repository`]; also if `root` cannot be read.
    pub fn from_repository_within(root: &Path, exclude: &[PathBuf]) -> Result<Self, CorpusError> {
        let repository = scan_repository_within(root, exclude)?;
        let bounds = Bounds::new(&repository.root)?;
        Self::load_bounded(&repository.root, &thconfigs(&repository), Some(bounds))
    }

    /// Whether `path` is a file that the corpus may name: inside the root if the corpus is
    /// bounded, without a test of a path outside.
    pub(crate) fn is_file(&self, path: &Path) -> bool {
        self.bounds
            .as_ref()
            .map_or_else(|| path.is_file(), |bounds| bounds.holds_file(path))
    }

    /// The file of the corpus at `path`.
    #[must_use]
    pub fn file(&self, path: &Path) -> Option<&CorpusFile> {
        self.index.get(path).map(|&index| &self.files[index])
    }

    /// Reads and parses a file of the corpus.
    ///
    /// # Errors
    ///
    /// [`CorpusError::Unknown`] if the file is not in the corpus, [`CorpusError::Io`] if it
    /// cannot be read.
    pub fn tree(&self, path: &Path) -> Result<SourceFile, CorpusError> {
        let file = self
            .file(path)
            .ok_or_else(|| CorpusError::Unknown(self.shown(path)))?;
        self.parse(file)
    }

    /// Reads and parses a file.
    ///
    /// # Errors
    ///
    /// [`CorpusError::Io`] if the file cannot be read.
    pub fn parse(&self, file: &CorpusFile) -> Result<SourceFile, CorpusError> {
        let bytes = std::fs::read(&file.path).map_err(|source| CorpusError::Io {
            path: self.shown(&file.path),
            source,
        })?;
        Ok(parse(&file.path, bytes, file.kind))
    }

    /// The survey context of a data file: the names of the surveys that hold its first
    /// inclusion, outermost first (rule V-02). Empty for a configuration file.
    #[must_use]
    pub fn context(&self, path: &Path) -> &[String] {
        self.contexts.get(path).map_or(&[], Vec::as_slice)
    }

    /// A path for messages: relative to the root when it is inside.
    #[must_use]
    pub fn shown(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .display()
            .to_string()
    }
}

fn thconfigs(repository: &Repository) -> Vec<PathBuf> {
    repository
        .projects
        .iter()
        .map(|project| project.thconfig.clone())
        .collect()
}
