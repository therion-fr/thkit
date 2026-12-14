//! `thkit` command-line tool.
//!
//! It compiles the Therion outputs of a survey repository and publishes them on ngkarst. For now
//! it has one command, `status`, which changes nothing; the commands that write land with issues
//! #3 and #4. Exit codes (rule S-36): 0 on success, 1 on error, 2 on a usage error.

mod config;
mod status;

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
    #[error("cannot write the output: {0}")]
    Output(#[from] std::io::Error),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Status { repo } => status::run(&repo, &mut std::io::stdout().lock()),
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
    use super::{Cli, LONG_VERSION};
    use clap::CommandFactory;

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
