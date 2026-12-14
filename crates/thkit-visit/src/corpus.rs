//! The corpus: projects loaded together, with one tree per file (rule V-01 of
//! `docs/specs/spec-visiteurs.md`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use thkit_parser::tree::SourceFile;
use thkit_parser::{
    Link, Project, ProjectCache, ReadError, ScanError, load_project_cached, scan_repository,
};

/// Error of the loading of a corpus.
#[derive(Debug, thiserror::Error)]
pub enum CorpusError {
    /// The repository cannot be scanned.
    #[error(transparent)]
    Scan(#[from] ScanError),
    /// A `thconfig` cannot be read.
    #[error(transparent)]
    Read(#[from] ReadError),
}

/// Projects loaded together, with the tree of each file that they read.
#[derive(Debug)]
pub struct Corpus {
    /// The folder that holds the files: paths are written relative to it in messages, and the
    /// comparator copies it.
    pub root: PathBuf,
    /// The projects, in the order of loading.
    pub projects: Vec<Project>,
    /// The tree of each file, once, in the order of first reading.
    pub files: Vec<SourceFile>,
    /// The inclusions resolved by every project, each once.
    pub links: Vec<Link>,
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
        let root = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
        let mut corpus = Self {
            root: thkit_parser::paths::normalize(&root),
            projects: Vec::new(),
            files: Vec::new(),
            links: Vec::new(),
            contexts: HashMap::new(),
            index: HashMap::new(),
        };
        let mut cache = ProjectCache::default();
        for thconfig in thconfigs {
            let loaded = load_project_cached(thconfig, &mut cache)?;
            for tree in loaded.trees {
                if !corpus.index.contains_key(&tree.path) {
                    corpus.index.insert(tree.path.clone(), corpus.files.len());
                    corpus.files.push(tree);
                }
            }
            for link in loaded.links {
                if !corpus.links.contains(&link) {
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
        let thconfigs: Vec<PathBuf> = repository
            .projects
            .iter()
            .map(|project| project.thconfig.clone())
            .collect();
        Self::load(&repository.root, &thconfigs)
    }

    /// The tree of a file of the corpus.
    #[must_use]
    pub fn file(&self, path: &Path) -> Option<&SourceFile> {
        self.index.get(path).map(|&index| &self.files[index])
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
