//! Development tasks of thkit: `cargo xtask <task>`.
//!
//! - `therion-version`: the `Dockerfile` builds the version of Therion that the parser follows
//!   (`thkit_parser::THERION_VERSION`).
//! - `reader-check`: local integration test of the reader against Therion, on a survey
//!   repository (see `reader_check`).
//! - `parse-check`: campaign of the structural parser on a repository: every file read by a
//!   project is written back unchanged, and every diagnostic is listed (see `parse_check`).
//! - `compile-check`: compile every project of a repository as `therion-update` does, and list the
//!   projects that do not compile (see `compile_check`).
//! - `tracking-trial`: trial of the tracking issue on a test repository of the forge (see
//!   `tracking_trial`).

mod compile_check;
mod parse_check;
mod reader_check;
mod tracking_trial;

use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask <task>

tasks:
  therion-version   check that the Dockerfile builds the Therion version of the parser
  reader-check <repository> [--exclude <folder>]... [--image <image>] [--jobs <n>]
                    compare the files that the reader reaches with those that Therion opens
  parse-check <repository> [--exclude <folder>]... [--strict]
                    parse every file of the projects, write it back, list the diagnostics
  compile-check <repository> [--exclude <folder>]... [--image <image>] [--only <text>]
                    compile every project in a copy, list the projects that do not compile
  tracking-trial <owner/name>
                    run the tracking issue on a test repository of the forge (GITEA_TOKEN)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["therion-version"] => therion_version(),
        ["tracking-trial", repository] => tracking_trial::run(repository),
        ["parse-check", rest @ ..] => {
            parse_check::Options::parse(rest).and_then(|options| parse_check::run(&options))
        }
        ["compile-check", rest @ ..] => {
            compile_check::Options::parse(rest).and_then(|options| compile_check::run(&options))
        }
        ["reader-check", rest @ ..] => {
            reader_check::Options::parse(rest).and_then(|options| reader_check::run(&options))
        }
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// The values of `ARG THERION_VERSION=` in a Dockerfile, in the order of the file: one per stage
/// that declares the argument.
fn dockerfile_therion_versions(dockerfile: &str) -> Vec<&str> {
    dockerfile
        .lines()
        .filter_map(|line| line.trim().strip_prefix("ARG THERION_VERSION="))
        .map(str::trim)
        .collect()
}

fn therion_version() -> Result<String, String> {
    let path = thkit_testkit::workspace_root().join("Dockerfile");
    let dockerfile = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let versions = dockerfile_therion_versions(&dockerfile);
    let Some(&first) = versions.first() else {
        return Err(format!("no ARG THERION_VERSION= in {}", path.display()));
    };
    if let Some(other) = versions.iter().find(|version| **version != first) {
        return Err(format!(
            "the Dockerfile names two Therion versions: {first} and {other}"
        ));
    }
    if first == thkit_parser::THERION_VERSION {
        Ok(format!("Therion {first}: Dockerfile and parser agree"))
    } else {
        Err(format!(
            "the Dockerfile builds Therion {first}, the parser follows Therion {}",
            thkit_parser::THERION_VERSION
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{dockerfile_therion_versions, therion_version};

    #[test]
    fn reads_each_therion_version_argument() {
        let dockerfile =
            "FROM x AS build\nARG THERION_VERSION=6.4.1\nFROM y\n  ARG THERION_VERSION=6.4.2\n";
        assert_eq!(dockerfile_therion_versions(dockerfile), ["6.4.1", "6.4.2"]);
        assert_eq!(dockerfile_therion_versions("FROM x\n"), Vec::<&str>::new());
    }

    #[test]
    fn dockerfile_and_parser_agree() {
        therion_version().unwrap();
    }
}
