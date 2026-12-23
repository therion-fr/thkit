//! The projects of a survey repository, and the reverse graph from files to projects (rules S-16
//! to S-18).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::paths::normalize;
use crate::project::{Bounds, Project, ProjectCache, ReadError, read_project_cached_within};

/// `true` if the name of a file makes it a candidate `thconfig` (rule S-16): `thconfig`, a name
/// that starts with `thconfig` (`thconfig.1`, `thconfigpdc`) or ends with `.thconfig`, `.thcfg`
/// or `.thc`, unless it is a backup copy.
#[must_use]
pub fn is_thconfig_name(name: &str) -> bool {
    let extension = [".thconfig", ".thcfg", ".thc"]
        .iter()
        .any(|suffix| name.ends_with(suffix) && name.len() > suffix.len());
    (name.starts_with("thconfig") || extension) && !is_backup_name(name)
}

/// `true` for the name of a backup copy: it ends with `.old`, `.bak`, `.orig`, `~`, ` copy`,
/// ` - Copie` or ` - Copy`, or starts with `Copie de ` or `Copy of `.
#[must_use]
pub fn is_backup_name(name: &str) -> bool {
    [".old", ".bak", ".orig", "~", " copy", " - Copie", " - Copy"]
        .iter()
        .any(|suffix| name.ends_with(suffix))
        || ["Copie de ", "Copy of "]
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// `true` if a text file of less than 1 MiB holds a `source` command at the start of a line: a
/// configuration file with an unusual name (rule S-16).
#[must_use]
pub fn declares_a_source(path: &Path) -> bool {
    if !std::fs::metadata(path).is_ok_and(|metadata| metadata.len() < 1 << 20) {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    !bytes.contains(&0)
        && crate::text::LineReader::new(&bytes)
            .any(|line| crate::text::split_word(&line.text).0 == "source")
}

/// The projects of a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    /// Normalized root of the repository.
    pub root: PathBuf,
    /// Projects, sorted by the path of their `thconfig`.
    pub projects: Vec<Project>,
    /// Candidates that another candidate loads with `input`, or that declare no `source`: they
    /// are not projects (rule S-17).
    pub fragments: Vec<PathBuf>,
}

/// Error of [`scan_repository`].
#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    /// A folder of the repository cannot be listed.
    #[error("cannot list {}: {source}", path.display())]
    List {
        /// The folder.
        path: PathBuf,
        /// Error of the file system.
        source: std::io::Error,
    },
    /// A candidate `thconfig` cannot be read.
    #[error(transparent)]
    Read(#[from] ReadError),
}

/// Finds and reads the projects of the repository at `root`. `exclude` holds folders relative to
/// the root, which the scan does not enter.
///
/// # Errors
///
/// [`ScanError`] if a folder cannot be listed or a candidate cannot be read.
pub fn scan_repository(root: &Path, exclude: &[PathBuf]) -> Result<Repository, ScanError> {
    scan(root, exclude, None)
}

/// [`scan_repository`], bounded to the files inside `root` (rule P-26): no project reads a file
/// outside `root`, as [`read_project_within`](crate::read_project_within) does. A candidate that
/// is a symbolic link to a file outside `root` is left out: it is neither a project nor a
/// fragment. A server that scans the repositories of its users calls this function.
///
/// # Errors
///
/// See [`scan_repository`]; [`ScanError::Read`] also if `root` cannot be read.
pub fn scan_repository_within(root: &Path, exclude: &[PathBuf]) -> Result<Repository, ScanError> {
    scan(root, exclude, Some(&Bounds::new(root)?))
}

fn scan(
    root: &Path,
    exclude: &[PathBuf],
    bounds: Option<&Bounds>,
) -> Result<Repository, ScanError> {
    let root = std::path::absolute(root)
        .map(|root| normalize(&root))
        .map_err(|source| ScanError::List {
            path: root.to_path_buf(),
            source,
        })?;
    let exclude: Vec<PathBuf> = exclude
        .iter()
        .map(|folder| normalize(&root.join(folder)))
        .collect();
    let mut candidates = Vec::new();
    find_candidates(&root, &exclude, bounds, &mut candidates)?;
    candidates.sort();
    let mut projects = Vec::with_capacity(candidates.len());
    let mut cache = ProjectCache::default();
    for candidate in &candidates {
        projects.push(read_project_cached_within(candidate, &mut cache, bounds)?);
    }
    let loaded: BTreeSet<PathBuf> = projects
        .iter()
        .flat_map(Project::config_inputs)
        .map(Path::to_path_buf)
        .collect();
    let fragments: Vec<PathBuf> = candidates
        .iter()
        .filter(|candidate| loaded.contains(*candidate))
        .cloned()
        .collect();
    // A candidate without any `source` is a fragment too (rule S-17).
    let (projects, unsourced): (Vec<Project>, Vec<Project>) = projects
        .into_iter()
        .filter(|project| !loaded.contains(&project.thconfig))
        .partition(|project| project.sources > 0);
    let mut fragments = fragments;
    fragments.extend(unsourced.into_iter().map(|project| project.thconfig));
    fragments.sort();
    Ok(Repository {
        root,
        projects,
        fragments,
    })
}

fn find_candidates(
    folder: &Path,
    exclude: &[PathBuf],
    bounds: Option<&Bounds>,
    found: &mut Vec<PathBuf>,
) -> Result<(), ScanError> {
    let list_error = |source| ScanError::List {
        path: folder.to_path_buf(),
        source,
    };
    for entry in std::fs::read_dir(folder).map_err(list_error)? {
        let entry = entry.map_err(list_error)?;
        let path = entry.path();
        let mut kind = entry.file_type().map_err(list_error)?;
        if kind.is_symlink() {
            // A link to a file counts as the file. A link to a folder is not followed: it could
            // make a loop (rule S-16). With a root, the file must stay inside it (rule P-26).
            if bounds.is_some_and(|bounds| !bounds.holds_file(&path)) {
                continue;
            }
            match std::fs::metadata(&path) {
                Ok(target) if target.is_file() => kind = target.file_type(),
                _ => continue,
            }
        }
        if kind.is_dir() {
            if entry.file_name() != ".git" && !exclude.contains(&path) {
                find_candidates(&path, exclude, bounds, found)?;
            }
        } else if kind.is_file() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_thconfig_name(&name)
                || (!name.contains('.') && !is_backup_name(&name) && declares_a_source(&path))
            {
                found.push(path);
            }
        }
    }
    Ok(())
}

/// For each file, the projects that read it, or would read it if it existed (rule S-18).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReverseGraph {
    root: PathBuf,
    dependents: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
}

impl ReverseGraph {
    /// The graph of the projects of a repository.
    #[must_use]
    pub fn new(repository: &Repository) -> Self {
        let mut dependents: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
        for project in &repository.projects {
            let files = project.files.iter().map(|file| file.path.clone());
            let tried = project
                .missing
                .iter()
                .flat_map(|missing| missing.tried.iter().cloned())
                .chain(project.shadowing.iter().cloned());
            // Therion reads `therion.ini` of its working folder: creating it changes the project.
            let init = project
                .thconfig
                .parent()
                .map(|folder| folder.join("therion.ini"));
            for path in files.chain(tried).chain(init) {
                dependents
                    .entry(path)
                    .or_default()
                    .insert(project.thconfig.clone());
            }
        }
        Self {
            root: repository.root.clone(),
            dependents,
        }
    }

    /// The `thconfig` of the projects that depend on `file`: an absolute path, or a path
    /// relative to the root of the repository, as Git gives it.
    pub fn dependents(&self, file: &Path) -> impl Iterator<Item = &Path> {
        self.dependents
            .get(&normalize(&self.root.join(file)))
            .into_iter()
            .flatten()
            .map(PathBuf::as_path)
    }

    /// The `thconfig` of the projects that a change of `files` touches.
    #[must_use]
    pub fn affected<'a>(&self, files: impl IntoIterator<Item = &'a Path>) -> BTreeSet<PathBuf> {
        files
            .into_iter()
            .flat_map(|file| {
                self.dependents(file)
                    .map(Path::to_path_buf)
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests fail loudly")]

    use super::{ReverseGraph, is_thconfig_name, scan_repository, scan_repository_within};
    use crate::paths::relative_to;
    use std::path::{Path, PathBuf};

    #[test]
    fn recognizes_thconfig_names() {
        for name in [
            "thconfig",
            "cavite.thconfig",
            "thconfigpdc",
            "thconfig-patricia",
            "thconfig.1",
            "main.thcfg",
            "x.thc",
        ] {
            assert!(is_thconfig_name(name), "{name}");
        }
        for name in [
            "thconfig.old",
            "thconfig.bak",
            "a.thconfig~",
            "thconfig - Copie",
            "Copie de thconfig",
            ".thconfig",
            "cave.th",
            "mythconfig",
        ] {
            assert!(!is_thconfig_name(name), "{name}");
        }
    }

    fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("thkit-repo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        root
    }

    #[test]
    fn finds_projects_skips_fragments_and_excluded_folders() {
        let root = tree(
            "scan",
            &[
                ("a/thconfig", "input ../layout.thconfig\nsource a.th\n"),
                ("a/a.th", "input ../shared\n"),
                ("shared.th", ""),
                ("b/cavite.thconfig", "source b\n"),
                ("layout.thconfig", "layout l\nendlayout\n"),
                ("unused.thconfig", "layout u\nendlayout\n"),
                ("c/Moussiere", "encoding utf-8\nsource m.th\n"),
                ("c/notes", "no command here\n"),
                ("c/Copie de thconfig", "source m.th\n"),
                ("old/thconfig", "source x\n"),
                ("a/thconfig.old", "source a.th\n"),
                (".git/thconfig", ""),
            ],
        );
        let repository = scan_repository(&root, &[PathBuf::from("old")]).unwrap();
        let projects: Vec<_> = repository
            .projects
            .iter()
            .map(|project| relative_to(&project.thconfig, &root))
            .collect();
        assert_eq!(projects, ["a/thconfig", "b/cavite.thconfig", "c/Moussiere"]);
        assert_eq!(
            repository
                .fragments
                .iter()
                .map(|fragment| relative_to(fragment, &root))
                .collect::<Vec<_>>(),
            ["layout.thconfig", "unused.thconfig"]
        );

        let graph = ReverseGraph::new(&repository);
        let dependents = |file: &str| -> Vec<String> {
            graph
                .dependents(&root.join(file))
                .map(|thconfig| relative_to(thconfig, &root))
                .collect()
        };
        assert_eq!(dependents("shared.th"), ["a/thconfig"]);
        assert_eq!(dependents("layout.thconfig"), ["a/thconfig"]);
        // b.th is missing: creating it changes the project of b.
        assert_eq!(dependents("b/b.th"), ["b/cavite.thconfig"]);
        assert_eq!(dependents("old/x.th"), Vec::<String>::new());
        // A path relative to the root, as Git gives it.
        assert_eq!(
            graph
                .dependents(Path::new("shared.th"))
                .map(|thconfig| relative_to(thconfig, &root))
                .collect::<Vec<_>>(),
            ["a/thconfig"]
        );
        // a/a.th includes `../shared`, found as shared.th after the file `shared` without
        // suffix: creating `shared` changes the project of a.
        assert_eq!(dependents("shared"), ["a/thconfig"]);
        // Creating therion.ini next to a thconfig changes its project.
        assert_eq!(dependents("b/therion.ini"), ["b/cavite.thconfig"]);
        let affected = graph.affected([root.join("a/a.th").as_path(), Path::new("/elsewhere")]);
        assert_eq!(affected.len(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn follows_links_to_files_but_not_to_folders() {
        let root = std::env::temp_dir().join(format!("thkit-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("models")).unwrap();
        std::fs::create_dir_all(root.join("cave")).unwrap();
        std::fs::write(root.join("models/cave.th"), "").unwrap();
        std::fs::write(root.join("models/model.thconfig"), "source cave.th\n").unwrap();
        std::os::unix::fs::symlink("../models/model.thconfig", root.join("cave/thconfig")).unwrap();
        // A link to a folder above would make a loop.
        std::os::unix::fs::symlink("..", root.join("cave/up")).unwrap();
        let repository = scan_repository(&root, &[]).unwrap();
        let projects: Vec<_> = repository
            .projects
            .iter()
            .map(|project| relative_to(&project.thconfig, &repository.root))
            .collect();
        assert_eq!(projects, ["cave/thconfig", "models/model.thconfig"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_root_bounds_the_scan() {
        let tree = tree(
            "within",
            &[
                ("outside/secret.th", "survey secret\nendsurvey\n"),
                ("outside/linked.thconfig", "source secret.th\n"),
                ("outside/plain", "source secret.th\n"),
                (
                    "depot/a/thconfig",
                    "source ../../outside/secret.th\nsource a.th\n",
                ),
                (
                    "depot/a/a.th",
                    "input link.th\ninput folder/secret.th\ninput ../shared\n",
                ),
                ("depot/b/thconfig", "source ../shared.th\n"),
                ("depot/shared.th", "input ../outside/secret.th\n"),
            ],
        );
        let root = tree.join("depot");
        let link = |target: &str, place: &str| {
            std::os::unix::fs::symlink(tree.join(target), root.join(place)).unwrap();
        };
        link("outside/secret.th", "a/link.th");
        link("outside", "a/folder");
        // Two candidates outside the root, by their name and by their content.
        link("outside/linked.thconfig", "b/linked.thconfig");
        link("outside/plain", "b/plain");
        // A candidate that stays inside the root is still read.
        link("depot/b/thconfig", "inside.thconfig");

        let repository = scan_repository_within(&root, &[]).unwrap();
        let projects: Vec<_> = repository
            .projects
            .iter()
            .map(|project| relative_to(&project.thconfig, &root))
            .collect();
        assert_eq!(projects, ["a/thconfig", "b/thconfig", "inside.thconfig"]);
        assert_eq!(repository.fragments, Vec::<PathBuf>::new());
        let files: Vec<_> = repository.projects[0]
            .files
            .iter()
            .map(|file| relative_to(&file.path, &root))
            .collect();
        assert_eq!(files, ["a/thconfig", "a/a.th", "shared.th"]);
        let missing: Vec<_> = repository.projects[0]
            .missing
            .iter()
            .map(|missing| missing.name.as_str())
            .collect();
        assert_eq!(
            missing,
            [
                "../../outside/secret.th",
                "link.th",
                "folder/secret.th",
                "../outside/secret.th"
            ]
        );
        // The cache of the scan gives `shared.th` to the second project: still bounded.
        assert_eq!(repository.projects[1].missing.len(), 1);

        // Without a root, the scan reads all of them.
        let repository = scan_repository(&root, &[]).unwrap();
        assert_eq!(repository.projects.len(), 5);
        assert_eq!(repository.projects[0].missing, []);
        std::fs::remove_dir_all(tree).unwrap();
    }
}
