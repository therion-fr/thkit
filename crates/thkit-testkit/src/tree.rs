//! A temporary tree of files, removed on drop.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// A temporary tree of files, removed on drop.
#[derive(Debug)]
pub struct TempTree(PathBuf);

impl TempTree {
    /// Writes `files` (relative path, content) in a new temporary folder.
    ///
    /// # Panics
    ///
    /// If a file cannot be written: the test fails.
    #[must_use]
    #[allow(clippy::expect_used, reason = "test support fails loudly")]
    pub fn new(name: &str, files: &[(&str, &[u8])]) -> Self {
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("thkit-{name}-{}-{count}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create the temporary folder");
        let tree = Self(root);
        for (path, bytes) in files {
            tree.write(path, bytes);
        }
        tree
    }

    /// Writes one file, with its folders.
    ///
    /// # Panics
    ///
    /// If the file cannot be written: the test fails.
    #[allow(clippy::expect_used, reason = "test support fails loudly")]
    pub fn write(&self, relative: &str, bytes: &[u8]) {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create a folder");
        }
        std::fs::write(path, bytes).expect("write a file");
    }

    /// Reads one file as text; empty if it does not exist.
    #[must_use]
    pub fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.0.join(relative)).unwrap_or_default()
    }

    /// Reads one file as bytes; empty if it does not exist.
    #[must_use]
    pub fn read_bytes(&self, relative: &str) -> Vec<u8> {
        std::fs::read(self.0.join(relative)).unwrap_or_default()
    }

    /// The root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.0
    }

    /// A path in the tree.
    #[must_use]
    pub fn path(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
