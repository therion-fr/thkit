//! The `thkit` binary: versions, help, and the command `status`.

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

/// A survey repository in a temporary folder.
struct Survey(std::path::PathBuf);

impl Survey {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("thkit-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self(root)
    }

    /// `thkit status` on the repository, with only the forge variables given.
    fn status(&self, forge: &[(&str, &str)]) -> std::process::Output {
        let mut command = Command::cargo_bin("thkit").unwrap();
        command.args(["status", "--repo"]).arg(&self.0);
        for name in [
            "GITHUB_SERVER_URL",
            "GITHUB_REPOSITORY",
            "GITEA_TOKEN",
            "NGKARST_URL",
            "NGKARST_TOKEN",
        ] {
            command.env_remove(name);
        }
        command.envs(forge.iter().copied());
        command.output().unwrap()
    }
}

impl Drop for Survey {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

const SURVEY: &[(&str, &str)] = &[
    (
        ".thkit.toml",
        "[ngkarst]\nurl = \"https://scasse.ngkarst.example\"\n[scan]\nexclude = [\"old\"]\n",
    ),
    (
        "zone/P9/cavite.thconfig",
        "input ../../layout.thconfig\nsource cavite\nexport map -o ../martel-p9.pdf\nexport model\n",
    ),
    ("zone/P9/cavite.th", "input data/gone\n"),
    ("layout.thconfig", "layout l\nendlayout\n"),
    ("old/thconfig", "source x\n"),
];

#[test]
fn status_lists_projects_files_exports_and_missing_inclusions() {
    let survey = Survey::new("status", SURVEY);
    let output = survey.status(&[]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    for expected in [
        "ngkarst: https://scasse.ngkarst.example (.thkit.toml)",
        "projects: 1, fragments: 1",
        "  fragment layout.thconfig",
        "\nzone/P9/cavite.thconfig\n  exports: 2\n",
        "    map plan pdf -> zone/martel-p9.pdf\n",
        "    model loch -> zone/P9/cave.lox (default name)\n",
        "  files: 3\n    zone/P9/cavite.thconfig\n    layout.thconfig\n    zone/P9/cavite.th\n",
        "    zone/P9/cavite.th:1: `data/gone` not found\n",
        "tracking issue: not read (no forge: set GITHUB_SERVER_URL)",
    ] {
        assert!(stdout.contains(expected), "{expected:?} not in:\n{stdout}");
    }
    assert!(!stdout.contains("old/thconfig"), "{stdout}");
}

/// The answer of `GET /user`: the account of the token, which wrote the tracking issues.
const BOT: &str = r#"{"login": "bot"}"#;

#[test]
fn status_reads_the_tracking_issue_without_changing_it() {
    use thkit_testkit::http::{MockServer, Reply};
    let survey = Survey::new("tracking", SURVEY);
    let body = "<!-- thkit:tracking-issue v1 -->\n## Links\n\n| thconfig | Cavity | Do not publish | Last run |\n\
                |---|---|---|---|\n| `zone/P9/cavite.thconfig` | 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09 | [x] | ok |\n\
                \n## Proposals\n\n## State\n\nLast processed commit: none\n";
    let issue = serde_json::json!([{
        "number": 12, "title": "thkit", "body": body,
        "html_url": "https://forge/o/r/issues/12", "updated_at": "t", "user": {"login": "bot"}
    }]);
    let server = MockServer::start(vec![
        Reply::json(200, BOT),
        Reply::json(200, &issue.to_string()),
        Reply::json(200, "[]"),
    ]);
    let output = survey.status(&[
        ("GITHUB_SERVER_URL", server.url()),
        ("GITHUB_REPOSITORY", "o/r"),
        ("GITEA_TOKEN", "secret-token"),
    ]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains(
            "tracking issue: #12 https://forge/o/r/issues/12\n  links: 1\n    zone/P9/cavite.thconfig: \
             cavity 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09, not published, last run: ok\n"
        ),
        "{stdout}"
    );
    assert!(!stdout.contains("secret-token"));
    let requests = server.finish();
    assert!(
        requests.iter().all(|request| request.method == "GET"),
        "{requests:?}"
    );
}

#[test]
fn status_stops_on_a_broken_tracking_issue() {
    use thkit_testkit::http::{MockServer, Reply};
    let survey = Survey::new("broken", SURVEY);
    let issue = serde_json::json!([{
        "number": 3, "title": "thkit", "body": "<!-- thkit:tracking-issue v1 -->\n## Links\n\n| x |\n",
        "html_url": "https://forge/o/r/issues/3", "updated_at": "t", "user": {"login": "bot"}
    }]);
    let server = MockServer::start(vec![
        Reply::json(200, BOT),
        Reply::json(200, &issue.to_string()),
        Reply::json(200, "[]"),
    ]);
    let output = survey.status(&[
        ("GITHUB_SERVER_URL", server.url()),
        ("GITHUB_REPOSITORY", "o/r"),
        ("GITEA_TOKEN", "t"),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        text(&output.stderr),
        "error: tracking issue, line 4: the header of the table is not the expected one: `| x |` \
         (https://forge/o/r/issues/3)\n"
    );
}

#[test]
fn status_names_an_unknown_configuration_key() {
    let survey = Survey::new("config", &[(".thkit.toml", "[scan]\nexcludes = []\n")]);
    let output = survey.status(&[]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(stderr.starts_with("error: invalid "), "{stderr}");
    assert!(stderr.contains("unknown field `excludes`"), "{stderr}");
}

#[test]
fn a_usage_error_exits_with_2() {
    let output = Command::cargo_bin("thkit")
        .unwrap()
        .args(["status", "--nope"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

/// A Therion that exports a model without any entrance.
fn fake_therion_without_entrance() -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    // One folder per call: parallel tests never write the same script.
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let number = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let folder =
        std::env::temp_dir().join(format!("thkit-cli-fake-{}-{number}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let script = folder.join("therion");
    std::fs::write(
        &script,
        "#!/bin/sh\necho '<kml><Folder></Folder></kml>' > thkit-entrances.kml\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

/// `thkit <command> --repo <survey>` with the forge and ngkarst of the test, and no Therion.
fn link(
    survey: &Survey,
    command: &str,
    extra: &[&str],
    forge: &str,
    ngkarst: &str,
) -> std::process::Output {
    let mut run = Command::cargo_bin("thkit").unwrap();
    run.arg(command).arg("--repo").arg(&survey.0);
    run.arg("--therion").arg(fake_therion_without_entrance());
    run.args(extra);
    run.env("GITHUB_SERVER_URL", forge)
        .env("GITHUB_REPOSITORY", "o/r")
        .env("GITEA_TOKEN", "forge-secret")
        .env("NGKARST_URL", ngkarst)
        .env("NGKARST_TOKEN", "ngk_secret");
    run.output().unwrap()
}

const CAVITIES: &str = r#"{"total":2,"page":1,"taille":500,"liste":[
    {"uuid":"0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09","nom":"Gouffre Martel P9","entrees":1},
    {"uuid":"1c8d3b7f-3a4e-4d2c-8b9f-6e5a4d3c2b1a","nom":"Gouffre Z1","entrees":1}]}"#;
const NO_ENTRANCE: &str = r#"{"total":0,"page":1,"taille":500,"liste":[]}"#;
const FOLDER: &str = r#"{"uuid":"2d9e4c80-4b5f-4e3d-9ca0-7f6b5e4d3c2b","titre":"P9/cavite.thconfig",
    "referenceExterne":"o/r#zone/P9/cavite.thconfig","verrouille":true,
    "porteur":{"type":"cavite","uuid":"0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09"}}"#;

#[test]
fn link_init_dry_run_reports_and_writes_nothing() {
    use thkit_testkit::http::{MockServer, Reply};
    let survey = Survey::new("link-dry", SURVEY);
    // The issue is read twice: for the renames, then for the pass.
    let forge = MockServer::start(vec![
        Reply::json(200, BOT),
        Reply::json(200, "[]"),
        Reply::json(200, BOT),
        Reply::json(200, "[]"),
    ]);
    let ngkarst = MockServer::start(vec![
        Reply::json(200, CAVITIES),
        Reply::json(200, NO_ENTRANCE),
        Reply::json(200, r#"{"dossiers":[]}"#),
    ]);
    let output = link(
        &survey,
        "link-init",
        &["--dry-run"],
        forge.url(),
        ngkarst.url(),
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("zone/P9/cavite.thconfig: link to Gouffre Martel P9"),
        "{stdout}"
    );
    assert!(stdout.contains("would create the folder"), "{stdout}");
    assert!(stdout.ends_with("dry run: nothing written\n"), "{stdout}");
    assert!(!stdout.contains("secret"));
    let requests: Vec<_> = forge.finish().into_iter().chain(ngkarst.finish()).collect();
    assert!(
        requests.iter().all(|request| request.method == "GET"),
        "{requests:?}"
    );
}

/// `link-init` on a repository without issue, with the given `.thkit.toml` and arguments: the
/// title and the description of the issue that it opens.
fn opened_issue(name: &str, config: &str, extra: &[&str]) -> (String, String) {
    use thkit_testkit::http::{MockServer, Reply};
    let mut files = SURVEY.to_vec();
    files.push((".thkit.toml", config));
    let survey = Survey::new(name, &files);
    let created = serde_json::json!({
        "number": 7, "title": "thkit", "body": "<!-- thkit:tracking-issue v1 -->",
        "html_url": "https://forge/o/r/issues/7", "updated_at": "t"
    });
    let forge = MockServer::start(vec![
        Reply::json(200, BOT),
        Reply::json(200, "[]"),
        Reply::json(200, BOT),
        Reply::json(200, "[]"),
        Reply::json(200, BOT),
        Reply::json(200, "[]"),
        Reply::json(201, &created.to_string()),
    ]);
    let ngkarst = MockServer::start(vec![
        Reply::json(200, CAVITIES),
        Reply::json(200, NO_ENTRANCE),
        Reply::json(200, r#"{"dossiers":[]}"#),
        Reply::json(201, FOLDER),
    ]);
    let output = link(&survey, "link-init", extra, forge.url(), ngkarst.url());
    assert!(output.status.success(), "{}", text(&output.stderr));
    let requests = forge.finish();
    let body: serde_json::Value = serde_json::from_str(&requests[6].body).unwrap();
    (
        body["title"].as_str().unwrap().to_owned(),
        body["body"].as_str().unwrap().to_owned(),
    )
}

#[test]
fn link_init_opens_the_issue_in_the_language_asked() {
    let french = "[ngkarst]\nurl = \"https://scasse.ngkarst.example\"\n";
    let with_key = |language: &str| format!("{french}[tracking]\nlanguage = \"{language}\"\n");

    // Without any setting: French.
    let (title, body) = opened_issue("lang-default", french, &[]);
    assert_eq!(title, "thkit : liens entre projets Therion et ngkarst");
    assert!(body.contains("## Liens"), "{body}");
    // The key of `.thkit.toml`.
    let (title, body) = opened_issue("lang-key", &with_key("en"), &[]);
    assert_eq!(title, "thkit: links between Therion projects and ngkarst");
    assert!(body.contains("## Links"), "{body}");
    // The option wins over the key.
    let (_, body) = opened_issue("lang-option", &with_key("en"), &["--language", "fr"]);
    assert!(body.contains("## Liens"), "{body}");
    let (_, body) = opened_issue("lang-option-en", french, &["--language", "en"]);
    assert!(body.contains("## Links"), "{body}");
}

#[test]
fn link_init_refuses_an_unknown_language() {
    let output = Command::cargo_bin("thkit")
        .unwrap()
        .args(["link-init", "--language", "de"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(text(&output.stderr).contains("expected `fr` or `en`"));
}

#[test]
fn link_init_writes_the_issue_and_the_folder_then_link_update_has_nothing_to_do() {
    use thkit_testkit::http::{MockServer, Reply};
    let survey = Survey::new("link-wet", SURVEY);
    let created = serde_json::json!({
        "number": 7, "title": "thkit", "body": "<!-- thkit:tracking-issue v1 -->",
        "html_url": "https://forge/o/r/issues/7", "updated_at": "t"
    });
    let forge = MockServer::start(vec![
        Reply::json(200, BOT),
        Reply::json(200, "[]"),
        Reply::json(200, BOT),
        Reply::json(200, "[]"),
        Reply::json(200, BOT),
        Reply::json(200, "[]"),
        Reply::json(201, &created.to_string()),
    ]);
    let ngkarst = MockServer::start(vec![
        Reply::json(200, CAVITIES),
        Reply::json(200, NO_ENTRANCE),
        Reply::json(200, r#"{"dossiers":[]}"#),
        Reply::json(201, FOLDER),
    ]);
    let output = link(&survey, "link-init", &[], forge.url(), ngkarst.url());
    assert!(output.status.success(), "{}", text(&output.stderr));
    let forge_requests = forge.finish();
    assert_eq!(forge_requests[6].method, "POST");
    let body: serde_json::Value = serde_json::from_str(&forge_requests[6].body).unwrap();
    let issue = body["body"].as_str().unwrap();
    assert!(
        issue.contains(
            "| `zone/P9/cavite.thconfig` | 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09 | [ ] | ok 0b7c2a6e"
        ),
        "{issue}"
    );
    let ngkarst_requests = ngkarst.finish();
    assert_eq!(ngkarst_requests[3].method, "POST");
    assert_eq!(
        ngkarst_requests[3].target,
        "/api/v1/cavites/0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09/dossiers"
    );

    // The issue now says the link is in line: `link-update` reads and writes nothing.
    let existing = serde_json::json!([{
        "number": 7, "title": "thkit", "body": issue,
        "html_url": "https://forge/o/r/issues/7", "updated_at": "t", "user": {"login": "bot"}
    }]);
    // Three reads of the issue, each of two pages: the second page is empty.
    let page = |_: usize| {
        [
            Reply::json(200, BOT),
            Reply::json(200, &existing.to_string()),
            Reply::json(200, "[]"),
        ]
    };
    let forge = MockServer::start((0..3).flat_map(page).collect());
    let list = format!(r#"{{"dossiers":[{FOLDER}]}}"#);
    let ngkarst = MockServer::start(vec![Reply::json(200, CAVITIES), Reply::json(200, &list)]);
    let output = link(
        &survey,
        "link-update",
        &["--all"],
        forge.url(),
        ngkarst.url(),
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    let requests: Vec<_> = forge.finish().into_iter().chain(ngkarst.finish()).collect();
    assert!(
        requests.iter().all(|request| request.method == "GET"),
        "{requests:?}"
    );
}

/// A survey whose `thconfig` declares the cavity P9, while its folder and its export name Z1.
const DECLARING: &[(&str, &str)] = &[
    (
        "zone/Z1/thconfig",
        "# ngkarst: cavite 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09\nsource cavite\nexport map -o z1.pdf\n",
    ),
    ("zone/Z1/cavite.th", "survey z1\nendsurvey\n"),
];

#[test]
fn link_init_links_the_declared_cavity_without_entrances_nor_therion() {
    use thkit_testkit::http::{MockServer, Reply};
    let survey = Survey::new("link-declared", DECLARING);
    let created = serde_json::json!({
        "number": 7, "title": "thkit", "body": "<!-- thkit:tracking-issue v1 -->",
        "html_url": "https://forge/o/r/issues/7", "updated_at": "t"
    });
    let forge = MockServer::start(vec![
        Reply::json(200, BOT),
        Reply::json(200, "[]"),
        Reply::json(200, BOT),
        Reply::json(200, "[]"),
        Reply::json(200, BOT),
        Reply::json(200, "[]"),
        Reply::json(201, &created.to_string()),
    ]);
    // No list of entrances: the declaration decides alone.
    let ngkarst = MockServer::start(vec![
        Reply::json(200, CAVITIES),
        Reply::json(200, r#"{"dossiers":[]}"#),
        Reply::json(201, FOLDER),
    ]);
    let output = link(&survey, "link-init", &[], forge.url(), ngkarst.url());
    assert!(output.status.success(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(
        stdout.contains(
            "zone/Z1/thconfig: link to Gouffre Martel P9 (0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09): \
             declaration in the thconfig"
        ),
        "{stdout}"
    );
    let forge_requests = forge.finish();
    let body: serde_json::Value = serde_json::from_str(&forge_requests[6].body).unwrap();
    let issue = body["body"].as_str().unwrap();
    assert!(
        issue.contains("| `zone/Z1/thconfig` | 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09 | [ ] | ok "),
        "{issue}"
    );
    let ngkarst_requests = ngkarst.finish();
    assert_eq!(ngkarst_requests.len(), 3, "{ngkarst_requests:?}");
    assert_eq!(ngkarst_requests[2].method, "POST");
    assert_eq!(
        ngkarst_requests[2].target,
        "/api/v1/cavites/0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09/dossiers"
    );
}

#[test]
fn a_pass_that_fails_gives_the_versions_first() {
    let survey = Survey::new("versions", SURVEY);
    let version = format!("thkit {}", env!("CARGO_PKG_VERSION"));
    for (command, end) in [
        ("link-init", ""),
        ("link-update", ""),
        ("therion-update", ", therion: unknown version"),
    ] {
        // Nothing listens on this port: the read of the tracking issue fails.
        let down = "http://127.0.0.1:1";
        let output = link(&survey, command, &["--dry-run"], down, down);
        assert!(!output.status.success(), "{command}");
        let stdout = text(&output.stdout);
        let first = stdout.lines().next().unwrap_or_default();
        assert!(
            first.starts_with(&version) && first.ends_with(end),
            "{command}: {stdout}"
        );
    }
}
