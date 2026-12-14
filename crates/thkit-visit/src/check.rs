//! The check: inclusions not found and orphan files (rule V-26 of
//! `docs/specs/spec-visiteurs.md`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use thkit_parser::paths::normalize;
use thkit_parser::{MissingInclude, is_backup_name};

use crate::corpus::Corpus;

/// What the check finds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Check {
    /// The inclusions not found, with the `thconfig` of their project.
    pub missing: Vec<(PathBuf, MissingInclude)>,
    /// The `.th` and `.th2` files of the root that no project reads, sorted.
    pub orphans: Vec<PathBuf>,
}

impl Check {
    /// Checks a corpus loaded from a repository; `exclude` holds the folders left out of the scan,
    /// relative to the root.
    ///
    /// # Errors
    ///
    /// The error of the file system if a folder cannot be listed.
    pub fn of(corpus: &Corpus, exclude: &[PathBuf]) -> std::io::Result<Self> {
        let mut check = Self::default();
        for project in &corpus.projects {
            for missing in &project.missing {
                check
                    .missing
                    .push((project.thconfig.clone(), missing.clone()));
            }
        }
        let read: BTreeSet<&Path> = corpus
            .projects
            .iter()
            .flat_map(|project| project.files.iter().map(|file| file.path.as_path()))
            .collect();
        let exclude: Vec<PathBuf> = exclude
            .iter()
            .map(|folder| normalize(&corpus.root.join(folder)))
            .collect();
        let mut found = Vec::new();
        find_sources(&corpus.root, &exclude, &mut found)?;
        found.sort();
        check.orphans = found
            .into_iter()
            .filter(|path| !read.contains(path.as_path()))
            .collect();
        Ok(check)
    }

    /// `true` if a project misses an inclusion: `thkit inspect` then fails (rule V-27).
    #[must_use]
    pub fn fails(&self) -> bool {
        !self.missing.is_empty()
    }
}

fn find_sources(
    folder: &Path,
    exclude: &[PathBuf],
    found: &mut Vec<PathBuf>,
) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() {
            if name != ".git" && !exclude.contains(&path) {
                find_sources(&path, exclude, found)?;
            }
        } else if is_source(&path) && !is_backup_name(&name) {
            found.push(path);
        }
    }
    Ok(())
}

/// `true` for a `.th` or `.th2` file, the case of the extension ignored.
fn is_source(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("th") || extension.eq_ignore_ascii_case("th2")
    })
}
