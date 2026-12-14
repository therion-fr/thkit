//! `thkit` command-line tool.
//!
//! It compiles the Therion outputs of a survey repository and publishes them on ngkarst. The
//! commands land with issues #3 and #4; this binary only answers `--version` and `--help`.

use clap::Parser;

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
struct Cli {}

fn main() {
    let Cli {} = Cli::parse();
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
