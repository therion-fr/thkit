//! The commands `inspect`, `move` and `rename-survey`.

#![allow(clippy::unwrap_used, reason = "tests fail loudly")]

use assert_cmd::Command;
use thkit_testkit::TempTree;

fn repository() -> TempTree {
    TempTree::new(
        "cli-visit",
        &[
            ("thconfig", b"source cave.th\n"),
            ("cave.th", b"survey cave\n  input data/a\nendsurvey\n"),
            (
                "data/a.th",
                b"survey a\n  centreline\n    1 2 3 4 5\n  endcentreline\nendsurvey\n",
            ),
        ],
    )
}

fn thkit(tree: &TempTree, args: &[&str]) -> (bool, String) {
    let output = Command::cargo_bin("thkit")
        .unwrap()
        .current_dir(tree.root())
        .args(args)
        .output()
        .unwrap();
    let mut text = String::from_utf8(output.stdout).unwrap();
    text.push_str(&String::from_utf8(output.stderr).unwrap());
    (output.status.success(), text)
}

#[test]
fn inspect_lists_the_objects_and_fails_on_a_missing_inclusion() {
    let tree = repository();
    let (ok, text) = thkit(&tree, &["inspect"]);
    assert!(ok, "{text}");
    assert!(text.contains("  survey a.cave data/a.th:1:8\n"), "{text}");
    assert!(
        text.contains("missing inclusions: 0\norphan files: 0\n"),
        "{text}"
    );
    tree.write("cave.th", b"survey cave\n  input data/b\nendsurvey\n");
    let (ok, text) = thkit(&tree, &["inspect"]);
    assert!(!ok);
    assert!(text.contains("  thconfig: cave.th:2 `data/b`\n"), "{text}");
    assert!(text.contains("orphan files: 1\n  data/a.th\n"), "{text}");
    assert!(text.ends_with("error: 1 inclusions not found\n"), "{text}");
}

/// Every file of the tree, with its content, sorted.
fn snapshot(tree: &TempTree) -> Vec<(String, String)> {
    fn walk(folder: &std::path::Path, root: &std::path::Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, root, out);
            } else {
                let name = path.strip_prefix(root).unwrap().display().to_string();
                out.push((name, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(tree.root(), tree.root(), &mut out);
    out.sort();
    out
}

#[test]
fn a_dry_run_writes_nothing() {
    let tree = repository();
    let before = snapshot(&tree);
    let (ok, text) = thkit(&tree, &["move", "data/a.th", "b.th", "--dry-run"]);
    assert!(ok, "{text}");
    assert_eq!(
        text,
        "move data/a.th -> b.th\ncave.th:2\n  -   input data/a\n  +   input b\n\
         dry run: nothing written\n"
    );
    assert_eq!(snapshot(&tree), before);
    let (ok, text) = thkit(&tree, &["rename-survey", "a.cave", "b", "--dry-run"]);
    assert!(ok, "{text}");
    assert_eq!(
        text,
        "data/a.th:1\n  - survey a\n  + survey b\ndry run: nothing written\n"
    );
    assert_eq!(snapshot(&tree), before);
}

#[test]
fn a_rename_writes_and_a_missing_survey_fails() {
    let tree = repository();
    let (ok, text) = thkit(&tree, &["rename-survey", "a.cave", "b"]);
    assert!(ok, "{text}");
    assert_eq!(
        tree.read("data/a.th"),
        "survey b\n  centreline\n    1 2 3 4 5\n  endcentreline\nendsurvey\n"
    );
    let before = snapshot(&tree);
    let (ok, text) = thkit(&tree, &["rename-survey", "x.cave", "b"]);
    assert!(!ok);
    assert!(text.contains("the survey does not exist"), "{text}");
    assert_eq!(snapshot(&tree), before);
}

#[test]
fn paths_are_relative_to_the_repository() {
    let tree = repository();
    let elsewhere = TempTree::new("cli-elsewhere", &[]);
    let repo = tree.root().display().to_string();
    let (ok, text) = thkit(&elsewhere, &["move", "data/a.th", "b.th", "--repo", &repo]);
    assert!(ok, "{text}");
    assert!(tree.path("b.th").is_file());
    assert_eq!(tree.read("cave.th"), "survey cave\n  input b\nendsurvey\n");
}

/// A fake Therion that writes the export `database`: one shot, whose length is the same in both
/// copies if `same`, else depends on the copy.
#[cfg(unix)]
fn fake_therion(folder: &TempTree, same: bool) -> String {
    use std::os::unix::fs::PermissionsExt as _;
    let length = if same {
        "1"
    } else {
        "$(case \"$PWD\" in */before*) echo 1;; *) echo 2;; esac)"
    };
    let script = format!(
        "#!/bin/sh\nprintf 'From,To,Length(m)\\n1@a,2@a,%s\\n' \"{length}\" > thkit-compare.csv\n"
    );
    folder.write("therion", script.as_bytes());
    let path = folder.path("therion");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.display().to_string()
}

#[cfg(unix)]
#[test]
fn compare_writes_only_if_the_centreline_stays() {
    let tree = repository();
    let tools = TempTree::new("cli-fake-therion", &[]);
    let same = fake_therion(&tools, true);
    let (ok, text) = thkit(
        &tree,
        &[
            "move",
            "data/a.th",
            "b.th",
            "--compare",
            "thconfig",
            "--therion",
            &same,
        ],
    );
    assert!(ok, "{text}");
    assert!(text.contains("identical: 1 shots\n"), "{text}");
    assert!(tree.path("b.th").is_file());

    let tree = repository();
    let tools = TempTree::new("cli-fake-therion", &[]);
    let different = fake_therion(&tools, false);
    let before = snapshot(&tree);
    let (ok, text) = thkit(
        &tree,
        &[
            "move",
            "data/a.th",
            "b.th",
            "--compare",
            "thconfig",
            "--therion",
            &different,
        ],
    );
    assert!(!ok);
    assert!(
        text.contains("different: 1 shots\n  - 1@a,2@a,1\n  + 1@a,2@a,2\n"),
        "{text}"
    );
    assert!(
        text.ends_with("error: the centreline changes: nothing written\n"),
        "{text}"
    );
    assert_eq!(snapshot(&tree), before);
}
