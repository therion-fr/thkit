//! Parser of Therion projects.
//!
//! For now the crate holds a minimal reader (issue #2): it follows `input`, `source`, `encoding`
//! and `export` the way Therion 6.4.1 does, and gives the files that a `thconfig` reaches, the
//! inclusions that it cannot find, the reverse graph from files to projects, and the exports.
//! The structural parser of issue #5 replaces the reader with the same results. The rules are
//! those of `docs/specs/spec-outil-socle.md` (S-01 to S-18).

pub mod export;
pub mod paths;
pub mod project;
pub mod repository;
pub mod text;

pub use export::{Export, ExportKind};
pub use project::{
    Diagnostic, FileRole, MissingInclude, Project, ProjectFile, ReadError, read_project,
};
pub use repository::{
    Repository, ReverseGraph, ScanError, declares_a_source, is_backup_name, is_thconfig_name,
    scan_repository,
};

/// Version of Therion whose syntax the parser follows.
///
/// The Docker image of the repository builds this exact version (`THERION_VERSION` in the
/// `Dockerfile`); `cargo xtask therion-version` checks that both agree.
pub const THERION_VERSION: &str = "6.4.1";

#[cfg(test)]
mod tests {
    use super::THERION_VERSION;

    #[test]
    fn therion_version_is_major_minor_patch() {
        let parts: Vec<&str> = THERION_VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "{THERION_VERSION}");
        for part in parts {
            assert!(part.parse::<u32>().is_ok(), "{THERION_VERSION}");
        }
    }
}
