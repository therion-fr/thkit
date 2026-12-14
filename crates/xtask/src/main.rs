//! Development tasks of thkit: `cargo xtask <task>`.
//!
//! - `therion-version`: the `Dockerfile` builds the version of Therion that the parser follows
//!   (`thkit_parser::THERION_VERSION`).

use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask <task>

tasks:
  therion-version   check that the Dockerfile builds the Therion version of the parser";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["therion-version"] => therion_version(),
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
