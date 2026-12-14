//! Lexical paths: the reader compares files by their normalized path, without touching the file
//! system, so that a symbolic link keeps the name that the project gives it.

use std::path::{Component, Path, PathBuf};

/// Removes the `.` components and folds each `..` into the component before it. A `..` at the
/// start of a relative path stays.
#[must_use]
pub fn normalize(path: &Path) -> PathBuf {
    let mut parts: Vec<Component<'_>> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match parts.last() {
                Some(Component::Normal(_)) => {
                    parts.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => parts.push(component),
            },
            _ => parts.push(component),
        }
    }
    parts.iter().collect()
}

/// `path` relative to `root`, with `/` separators; `path` itself if it is not under `root`.
#[must_use]
pub fn relative_to(path: &Path, root: &Path) -> String {
    let Ok(relative) = path.strip_prefix(root) else {
        return path.to_string_lossy().into_owned();
    };
    relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::{normalize, relative_to};
    use std::path::{Path, PathBuf};

    #[test]
    fn folds_dots() {
        assert_eq!(
            normalize(Path::new("/a/b/../c/./d")),
            PathBuf::from("/a/c/d")
        );
        assert_eq!(normalize(Path::new("/../a")), PathBuf::from("/a"));
        assert_eq!(
            normalize(Path::new("../a/../../b")),
            PathBuf::from("../../b")
        );
    }

    #[test]
    fn writes_relative_paths_with_slashes() {
        assert_eq!(relative_to(Path::new("/r/a/b"), Path::new("/r")), "a/b");
        assert_eq!(relative_to(Path::new("/x/a"), Path::new("/r")), "/x/a");
    }
}
