//! Test support of thkit, not published: paths of the repository, a local HTTP server for the
//! clients, and temporary trees of Therion files.

pub mod http;
pub mod tree;

pub use tree::TempTree;

use std::path::{Path, PathBuf};

/// Root of the workspace: the folder of the top `Cargo.toml`.
#[must_use]
pub fn workspace_root() -> PathBuf {
    // This crate lives in <root>/crates/thkit-testkit.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::workspace_root;

    #[test]
    fn workspace_root_holds_the_top_manifest() {
        let manifest = std::fs::read_to_string(workspace_root().join("Cargo.toml")).unwrap();
        assert!(manifest.contains("[workspace]"));
    }
}
