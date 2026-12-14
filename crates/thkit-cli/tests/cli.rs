//! The `thkit` binary answers `-V`, `--version` and `--help`.

// A helper of an integration test is not a `#[test]` function: clippy.toml does not exempt it.
#![allow(
    clippy::unwrap_used,
    reason = "a failed unwrap fails the test that called the helper"
)]

use assert_cmd::Command;

fn stdout_of(arg: &str) -> String {
    let output = Command::cargo_bin("thkit")
        .unwrap()
        .arg(arg)
        .output()
        .unwrap();
    assert!(output.status.success(), "thkit {arg}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn short_version_prints_name_and_version() {
    assert_eq!(
        stdout_of("-V"),
        format!("thkit {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn long_version_adds_the_therion_syntax() {
    let stdout = stdout_of("--version");
    assert!(
        stdout.starts_with(&format!("thkit {}\n", env!("CARGO_PKG_VERSION"))),
        "{stdout}"
    );
    assert!(stdout.contains("Therion syntax "), "{stdout}");
}

#[test]
fn help_succeeds() {
    assert!(stdout_of("--help").contains("Usage: thkit"));
}
