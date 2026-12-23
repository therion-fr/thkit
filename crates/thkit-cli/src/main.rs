//! `thkit` command-line tool.
//!
//! It compiles the Therion outputs of a survey repository and publishes them on ngkarst. `status`
//! and `inspect` change nothing; `move` and `rename-survey` rewrite the repository, with a dry run
//! and a comparison by Therion; `link-init` and `link-update` link each project to a cavity of
//! ngkarst; `therion-update` compiles the projects and publishes their outputs. Exit codes (rule S-36): 0 on
//! success, 1 on error, 2 on a usage error.

mod config;
mod inspect;
mod link;
mod publish;
mod status;
mod transform;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Long version: the version of thkit, then the version of Therion whose syntax it reads.
const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "\nTherion syntax ",
    // Kept equal to thkit_parser::THERION_VERSION by the test `long_version_names_therion`.
    "6.4.1"
);

/// The commit that the image was built from (`THKIT_REVISION` of the `Dockerfile`).
const REVISION: Option<&str> = option_env!("THKIT_REVISION");

/// The first words of the log of a command: the version of thkit, with the start of the commit
/// `revision` if the build knows it. The image `main` always has the version of the last release:
/// only the commit tells two builds apart.
pub(crate) fn version_text(revision: Option<&str>) -> String {
    let version = env!("CARGO_PKG_VERSION");
    match revision.map(short).filter(|revision| !revision.is_empty()) {
        Some(revision) => format!("thkit {version} ({revision})"),
        None => format!("thkit {version}"),
    }
}

/// The first eight characters of a commit.
pub(crate) fn short(commit: &str) -> String {
    commit.chars().take(8).collect()
}

/// Therion toolkit for cave survey repositories.
#[derive(Debug, Parser)]
#[command(name = "thkit", version, long_version = LONG_VERSION)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Show the Therion projects of the repository and the tracking issue; change nothing.
    Status {
        /// Root of the survey repository.
        #[arg(long, default_value = ".")]
        repo: PathBuf,
    },
    /// List the surveys, scraps and maps, the inclusions not found and the orphan files; change
    /// nothing. Fails if a project misses an inclusion.
    Inspect {
        /// Root of the survey repository.
        #[arg(long, default_value = ".")]
        repo: PathBuf,
    },
    /// Move or rename a data file, an image or a sketch, and fix every path that names it.
    Move {
        /// The file.
        from: PathBuf,
        /// Its new path.
        to: PathBuf,
        #[command(flatten)]
        options: transform::Options,
    },
    /// Propose a cavity of ngkarst for each Therion project without a link, and write the links
    /// that the clues make sure of in the tracking issue.
    LinkInit(link::run::InitArgs),
    /// Bring the folders of ngkarst in line with the tracking issue.
    LinkUpdate(link::run::UpdateArgs),
    /// Compile the linked projects that the commits touched, and publish their outputs in their
    /// folders of ngkarst.
    TherionUpdate(publish::run::UpdateArgs),
    /// Compile the projects that a pull request touches, check the versioned `.xvi` files, and
    /// keep one report in a comment of the pull request. Fails if a check fails.
    CheckPr(publish::run::CheckArgs),
    /// Rename a survey, and fix every reference that goes through it.
    RenameSurvey {
        /// The full name of the survey, innermost first: `b.part.cave`.
        survey: String,
        /// The new name.
        name: String,
        #[command(flatten)]
        options: transform::Options,
    },
}

/// Error of a command: exit code 1.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error(transparent)]
    Config(#[from] config::ConfigError),
    #[error(transparent)]
    Scan(#[from] thkit_parser::ScanError),
    #[error(transparent)]
    Tracking(#[from] thkit_forge::tracking::SyncError),
    #[error(transparent)]
    Ngkarst(#[from] thkit_ngkarst::Error),
    #[error(transparent)]
    Corpus(#[from] thkit_visit::CorpusError),
    #[error(transparent)]
    Transform(#[from] thkit_visit::TransformError),
    #[error(transparent)]
    Edit(#[from] thkit_visit::EditError),
    #[error(transparent)]
    Compare(#[from] thkit_visit::CompareError),
    #[error("no tracking issue: run `thkit link-init` first")]
    NoTrackingIssue,
    #[error("{0} rows ended in an error")]
    Links(usize),
    #[error("{0} projects failed")]
    Publish(usize),
    #[error("{0} projects fail their check")]
    Check(usize),
    #[error("{0}")]
    Git(String),
    #[error("the centreline changes: nothing written")]
    Different,
    #[error("{0} inclusions not found")]
    Missing(usize),
    #[error("cannot write the output: {0}")]
    Output(#[from] std::io::Error),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Status { repo } => status::run(&repo, &mut std::io::stdout().lock()),
        Command::Inspect { repo } => inspect::run(&repo, &mut std::io::stdout().lock()),
        Command::Move { from, to, options } => transform::run(
            &transform::Transform::Move {
                from: &from,
                to: &to,
            },
            &options,
            &mut std::io::stdout().lock(),
        ),
        Command::LinkInit(args) => link::run::init(&args, &mut std::io::stdout().lock()),
        Command::LinkUpdate(args) => link::run::update(&args, &mut std::io::stdout().lock()),
        Command::TherionUpdate(args) => publish::run::update(&args, &mut std::io::stdout().lock()),
        Command::CheckPr(args) => publish::run::check(&args, &mut std::io::stdout().lock()),
        Command::RenameSurvey {
            survey,
            name,
            options,
        } => transform::run(
            &transform::Transform::RenameSurvey {
                full: &survey,
                new: &name,
            },
            &options,
            &mut std::io::stdout().lock(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cli, LONG_VERSION, version_text};
    use clap::CommandFactory;

    #[test]
    fn the_log_names_the_commit_of_the_build_if_it_is_known() {
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(version_text(None), format!("thkit {version}"));
        // The build argument of the image is empty by default.
        assert_eq!(version_text(Some("")), format!("thkit {version}"));
        assert_eq!(
            version_text(Some("1cae70d2aa05089e")),
            format!("thkit {version} (1cae70d2)")
        );
    }

    #[test]
    fn command_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn long_version_names_therion() {
        assert!(
            LONG_VERSION.ends_with(&format!("Therion syntax {}", thkit_parser::THERION_VERSION))
        );
    }
}
