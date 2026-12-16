//! `cargo xtask tracking-trial <owner/name>`: trial of the tracking issue on a test repository of
//! the forge (validation of issue #2).
//!
//! 1. First run: thkit opens the tracking issue.
//! 2. A human correction: a cavity on one row, the Do not publish box on the other.
//! 3. Second run: thkit reads the issue, keeps the correction, writes the new states.
//! 4. Third run: nothing changes, thkit does not write.
//! 5. `thkit status` shows the issue and does not change it.
//! 6. The trial closes the issue.
//!
//! Environment: `GITEA_TOKEN` (a token that may write the issues of the repository), and
//! `GITHUB_SERVER_URL` (by default `https://archive.cds74.org`).

use std::path::Path;
use std::process::Command;

use thkit_forge::tracking::{Language, MARKER, SyncAction, sync};
use thkit_forge::{Forge, Gitea, Issue};

const UUID: &str = "0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09";

pub(crate) fn run(repository: &str) -> Result<String, String> {
    let server = std::env::var("GITHUB_SERVER_URL")
        .unwrap_or_else(|_| "https://archive.cds74.org".to_owned());
    let token = std::env::var("GITEA_TOKEN").map_err(|_| "set GITEA_TOKEN".to_owned())?;
    let forge = Gitea::new(&server, repository, &token);
    let text = |error: &dyn std::fmt::Display| error.to_string();
    if let Some(issue) = forge
        .find_open_issue(MARKER)
        .map_err(|error| text(&error))?
    {
        return Err(format!(
            "{repository} already has a tracking issue: close {} first",
            issue.url
        ));
    }
    // Each step prints its line at once: if a later step fails, the output shows how far the
    // trial went.
    let step = |line: String| println!("{line}");

    let survey = std::env::temp_dir().join(format!("thkit-trial-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&survey);
    for (path, content) in [
        ("cave/thconfig", "source cave.th\n"),
        ("cave/cave.th", ""),
        ("other/cavite.thconfig", "source other.th\n"),
        ("other/other.th", ""),
    ] {
        let path = survey.join(path);
        let folder = path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(folder).map_err(|error| text(&error))?;
        std::fs::write(&path, content).map_err(|error| text(&error))?;
    }

    let (issue, _, action) =
        sync(&forge, &found("new"), Some("aaaaaaa"), Language::En).map_err(|error| text(&error))?;
    expect(
        action == SyncAction::Created,
        "the first run opens the issue",
    )?;
    step(format!("1. first run: opened {}", issue.url));

    // Steps 2 to 5; the issue is closed even if one of them fails.
    let result = check_runs(&forge, &issue, &survey, &server, repository, &token);
    let closed = forge
        .close_issue(issue.number)
        .map_err(|error| text(&error));
    let _ = std::fs::remove_dir_all(&survey);
    match (result, closed) {
        (Err(step), Err(close)) => {
            return Err(format!(
                "{step}; the issue #{} stays open: {close}",
                issue.number
            ));
        }
        (Err(step), Ok(_)) => return Err(step),
        (Ok(()), Err(close)) => return Err(close),
        (Ok(()), Ok(_)) => {}
    }
    step(format!("6. issue #{} closed", issue.number));
    Ok(format!("tracking trial passed on {repository}"))
}

/// Steps 2 to 5: a human correction, two more runs, and `thkit status`.
fn check_runs(
    forge: &Gitea,
    issue: &Issue,
    survey: &Path,
    server: &str,
    repository: &str,
    token: &str,
) -> Result<(), String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let step = |line: String| println!("{line}");
    let corrected = issue
        .body
        .replace(
            "| `cave/thconfig` |  | [ ] |",
            &format!("| `cave/thconfig` | {UUID} | [ ] |"),
        )
        .replace(
            "| `other/cavite.thconfig` |  | [ ] |",
            "| `other/cavite.thconfig` |  | [x] |",
        );
    expect(
        corrected != issue.body,
        "the correction applies to the issue",
    )?;
    forge
        .update_issue_body(issue.number, &corrected)
        .map_err(|error| text(&error))?;
    step("2. human correction: cavity on cave/thconfig, Do not publish on other".to_owned());

    let (_, tracking, action) =
        sync(forge, &found("ok"), Some("bbbbbbb"), Language::En).map_err(|error| text(&error))?;
    expect(
        action == SyncAction::Updated,
        "the second run writes the new states",
    )?;
    let cave = &tracking.links[0];
    let other = &tracking.links[1];
    expect(
        cave.cavity.as_ref().map(|cavity| cavity.uuid.as_str()) == Some(UUID)
            && other.do_not_publish
            && cave.last_run == "ok",
        "the second run keeps the correction",
    )?;
    step("3. second run: correction kept, states written".to_owned());

    let (_, _, action) =
        sync(forge, &found("ok"), Some("bbbbbbb"), Language::En).map_err(|error| text(&error))?;
    expect(
        action == SyncAction::Unchanged,
        "the third run writes nothing",
    )?;
    step("4. third run: nothing to write".to_owned());

    check_status(forge, issue.number, survey, server, repository, token)?;
    step("5. thkit status: issue shown, unchanged".to_owned());

    Ok(())
}

/// Step 5: `thkit status` shows the issue, does not change it and does not show the token.
fn check_status(
    forge: &Gitea,
    number: u64,
    survey: &Path,
    server: &str,
    repository: &str,
    token: &str,
) -> Result<(), String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let before = forge.issue(number).map_err(|error| text(&error))?;
    let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .args(["run", "-q", "-p", "thkit-cli", "--", "status", "--repo"])
        .arg(survey)
        .env("GITHUB_SERVER_URL", server)
        .env("GITHUB_REPOSITORY", repository)
        .env("GITEA_TOKEN", token)
        .output()
        .map_err(|error| text(&error))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let after = forge.issue(number).map_err(|error| text(&error))?;
    expect(
        output.status.success(),
        &format!(
            "thkit status succeeds (stderr: {})",
            hide_token(&stderr, token)
        ),
    )?;
    expect(
        stdout.contains(&format!("tracking issue: #{number}"))
            && stdout.contains(&format!(
                "cave/thconfig: cavity {UUID}, published, last run: ok"
            ))
            && stdout.contains("other/cavite.thconfig: cavity not set, not published"),
        "thkit status shows the issue",
    )?;
    expect(
        before.updated_at == after.updated_at && before.body == after.body,
        "thkit status changes nothing",
    )?;
    expect(
        !stdout.contains(token) && !stderr.contains(token),
        "thkit status does not show the token",
    )?;
    Ok(())
}

/// The text with every occurrence of the token replaced: a failure message must not show it.
fn hide_token(text: &str, token: &str) -> String {
    if token.is_empty() {
        text.trim().to_owned()
    } else {
        text.replace(token, "<token>").trim().to_owned()
    }
}

/// The projects of the survey, all in the same state.
fn found(state: &str) -> Vec<(String, String)> {
    vec![
        ("cave/thconfig".to_owned(), state.to_owned()),
        ("other/cavite.thconfig".to_owned(), state.to_owned()),
    ]
}

fn expect(condition: bool, what: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("trial failed: {what}"))
    }
}

#[cfg(test)]
mod tests {
    use super::hide_token;

    #[test]
    fn hides_the_token() {
        assert_eq!(
            hide_token("bad s3cret and s3cret\n", "s3cret"),
            "bad <token> and <token>"
        );
        assert_eq!(hide_token("plain\n", ""), "plain");
    }
}
