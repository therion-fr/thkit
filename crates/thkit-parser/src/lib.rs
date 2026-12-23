//! Lossless parser of Therion projects.
//!
//! - [`tree`]: the lossless tree of a file, written back byte for byte, with its blocks, typed
//!   commands, positions and diagnostics (`docs/specs/spec-parseur.md`, rules P-01 to P-19).
//! - [`project`]: the loading of a project from its `thconfig`: files reached, inclusions not
//!   found, exports, survey tree, occurrences of names and paths (rules S-06 to S-18 of
//!   `docs/specs/spec-outil-socle.md`, P-20 to P-22).
//! - [`repository`]: the projects of a repository and the reverse graph from files to projects.

pub mod export;
pub mod lex;
pub mod lines;
pub mod occurrences;
pub mod paths;
pub mod project;
pub mod repository;
pub mod text;
pub mod tree;
pub mod typed;

pub use export::{Export, ExportKind};
pub use occurrences::{Occurrence, OccurrenceKind};
pub use project::{
    Bounds, Diagnostic, FileContext, FileRole, Link, LoadedProject, MissingInclude, Project,
    ProjectCache, ProjectFile, ReadError, SurveyNode, load_project, load_project_cached,
    load_project_cached_within, read_project, read_project_cached, read_project_within,
};
pub use repository::{
    Repository, ReverseGraph, ScanError, declares_a_source, is_backup_name, is_thconfig_name,
    scan_repository, scan_repository_within,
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
