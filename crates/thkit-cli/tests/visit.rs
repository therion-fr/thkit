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

#[test]
fn a_dry_run_writes_nothing() {
    let tree = repository();
    let (ok, text) = thkit(&tree, &["move", "data/a.th", "b.th", "--dry-run"]);
    assert!(ok, "{text}");
    assert_eq!(
        text,
        "move data/a.th -> b.th\ncave.th:2\n  -   input data/a\n  +   input b\n\
         dry run: nothing written\n"
    );
    assert!(tree.path("data/a.th").is_file());
    let (ok, text) = thkit(&tree, &["rename-survey", "a.cave", "b"]);
    assert!(ok, "{text}");
    assert_eq!(
        tree.read("data/a.th"),
        "survey b\n  centreline\n    1 2 3 4 5\n  endcentreline\nendsurvey\n"
    );
    let (ok, text) = thkit(&tree, &["rename-survey", "x.cave", "b"]);
    assert!(!ok);
    assert!(text.contains("the survey does not exist"), "{text}");
}
