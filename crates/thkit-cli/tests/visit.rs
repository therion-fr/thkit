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

/// What the fake Therion does.
#[cfg(unix)]
#[derive(Clone, Copy)]
enum Fake {
    /// The same shot in both copies.
    Same,
    /// A shot whose length depends on the copy.
    Different,
    /// The same shot, and an output whose CRC depends on the copy.
    OutputChanges,
    /// The same shot, and an output that only the copy "after" holds.
    OutputAfterOnly,
    /// It fails.
    Fails,
    /// It gives no shot.
    NoShot,
    /// It succeeds and writes nothing.
    Silent,
}

/// A fake Therion that writes the export `database`, in the folder where it runs.
#[cfg(unix)]
fn fake_therion(folder: &TempTree, fake: Fake) -> String {
    use std::os::unix::fs::PermissionsExt as _;
    let by_copy = "$(case \"$PWD\" in */before*) echo 1;; *) echo 2;; esac)";
    // The length is 1 only if the copy holds what it must: the old path before the move, the
    // new one after. A batch not applied in the copy "after" gives another shot.
    let applied = "$(case \"$PWD\" in \
        */before*) grep -q 'input data/a$' cave.th && echo 1 || echo 9;; \
        *) grep -q 'input b$' cave.th && echo 1 || echo 9;; esac)";
    let shot = |length: &str| {
        format!("printf 'From,To,Length(m)\\n1@a,2@a,%s\\n' \"{length}\" > thkit-compare.csv\n")
    };
    let body = match fake {
        Fake::Same => shot(applied),
        Fake::Different => shot(by_copy),
        Fake::OutputChanges => {
            format!("{}echo \"{by_copy}\" > out.pdf.crc\n", shot(applied))
        }
        Fake::OutputAfterOnly => format!(
            "{}case \"$PWD\" in */before*) ;; *) echo 2 > out.pdf.crc;; esac\n",
            shot(applied)
        ),
        Fake::Fails => "echo 'therion: error -- broken' > therion.log\nexit 1\n".to_owned(),
        Fake::NoShot => "echo 'From,To,Length(m)' > thkit-compare.csv\n".to_owned(),
        Fake::Silent => "exit 0\n".to_owned(),
    };
    // The fake fails unless it gets the arguments of the comparator, and the envelope that
    // loads the thconfig and exports the database.
    let check = "case \"$*\" in \
        '--reproducible-output --generate-output-crc thkit-compare.thconfig') ;; \
        *) echo \"therion: unexpected arguments: $*\" > therion.log; exit 3;; esac\n\
        grep -q '^input ' thkit-compare.thconfig && grep -q 'database' thkit-compare.thconfig \
        || { echo 'therion: broken envelope' > therion.log; exit 4; }\n";
    folder.write("therion", format!("#!/bin/sh\n{check}{body}").as_bytes());
    let path = folder.path("therion");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.display().to_string()
}

/// `thkit move data/a.th b.th --compare thconfig` with a fake Therion.
#[cfg(unix)]
fn compared_move(tree: &TempTree, fake: Fake) -> (bool, String) {
    let tools = TempTree::new("cli-fake-therion", &[]);
    let therion = fake_therion(&tools, fake);
    thkit(
        tree,
        &[
            "move",
            "data/a.th",
            "b.th",
            "--compare",
            "thconfig",
            "--therion",
            &therion,
        ],
    )
}

#[cfg(unix)]
#[test]
fn compare_writes_only_if_the_centreline_stays() {
    let tree = repository();
    let (ok, text) = compared_move(&tree, Fake::Same);
    assert!(ok, "{text}");
    assert!(text.contains("identical: 1 shots\n"), "{text}");
    assert!(tree.path("b.th").is_file());

    let tree = repository();
    let (ok, text) = compared_move(&tree, Fake::OutputChanges);
    assert!(ok, "{text}");
    assert!(
        text.contains("same centreline: 1 shots\n  changed out.pdf.crc 1 2\n"),
        "{text}"
    );
    assert!(tree.path("b.th").is_file());

    let tree = repository();
    let (ok, text) = compared_move(&tree, Fake::OutputAfterOnly);
    assert!(ok, "{text}");
    assert!(
        text.contains("same centreline: 1 shots\n  changed out.pdf.crc"),
        "{text}"
    );
    assert!(tree.path("b.th").is_file());

    for (fake, end) in [
        (
            Fake::Different,
            "error: the centreline changes: nothing written\n",
        ),
        (Fake::Fails, "therion: error -- broken\n"),
    ] {
        let tree = repository();
        let before = snapshot(&tree);
        let (ok, text) = compared_move(&tree, fake);
        assert!(!ok);
        assert!(text.ends_with(end), "{text}");
        assert_eq!(snapshot(&tree), before);
    }
}

/// The comparisons that would prove nothing, or let Therion write out of the repository, fail
/// and write nothing.
#[cfg(unix)]
#[test]
fn refuses_a_comparison_that_proves_nothing_or_leaves_the_repository() {
    let expect = |tree: &TempTree, fake: Fake, args: &[&str], end: &str| {
        let tools = TempTree::new("cli-fake-therion", &[]);
        let therion = fake_therion(&tools, fake);
        let before = snapshot(tree);
        let mut all = vec!["move", "data/a.th", "b.th", "--therion", &therion];
        all.extend(args);
        let (ok, text) = thkit(tree, &all);
        assert!(!ok, "{text}");
        assert!(text.ends_with(end), "{text}");
        assert_eq!(snapshot(tree), before);
    };
    // No shot.
    let tree = repository();
    let compare = ["--compare", "thconfig"];
    expect(
        &tree,
        Fake::NoShot,
        &compare,
        "error: thconfig gives no shot: no comparison\n",
    );
    // A thconfig that no project has.
    let tree = repository();
    expect(
        &tree,
        Fake::Same,
        &["--compare", "none/thconfig"],
        "error: none/thconfig is not the thconfig of a project of the repository\n",
    );
    // A project that does not read the moved file.
    let tree = repository();
    tree.write("other/thconfig", b"source other.th\n");
    tree.write("other/other.th", b"survey other\nendsurvey\n");
    expect(
        &tree,
        Fake::Same,
        &["--compare", "other/thconfig"],
        "error: other/thconfig reads none of the files that the change touches: no comparison\n",
    );
    // An output outside the repository.
    let tree = repository();
    tree.write("thconfig", b"source cave.th\nexport map -o ../plan.pdf\n");
    let end = format!(
        "error: the output {} lies outside the repository: no comparison\n",
        tree.root().parent().unwrap().join("plan.pdf").display()
    );
    expect(&tree, Fake::Same, &compare, &end);
    // A link out of the repository.
    let tree = repository();
    let outside = TempTree::new("cli-outside-link", &[("x.txt", b"x\n")]);
    std::os::unix::fs::symlink(outside.root(), tree.path("out")).unwrap();
    let end = format!(
        "error: the link {} leads out of the repository: no comparison\n",
        tree.path("out").display()
    );
    expect(&tree, Fake::Same, &compare, &end);
    assert_eq!(outside.read("x.txt"), "x\n");
}

/// Links inside the repository are copied, and a work folder inside the repository is not
/// copied into itself.
#[cfg(unix)]
#[test]
fn compares_with_links_inside_and_a_work_folder_inside() {
    let tree = repository();
    std::os::unix::fs::symlink("data", tree.path("alias")).unwrap();
    std::os::unix::fs::symlink(tree.path("data"), tree.path("absolute")).unwrap();
    tree.write("tmp/.keep", b"");
    let tools = TempTree::new("cli-fake-therion", &[]);
    let therion = fake_therion(&tools, Fake::Same);
    let output = Command::cargo_bin("thkit")
        .unwrap()
        .current_dir(tree.root())
        .env("TMPDIR", tree.path("tmp"))
        .args([
            "move",
            "data/a.th",
            "b.th",
            "--compare",
            "thconfig",
            "--therion",
            &therion,
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{text}");
    assert!(text.contains("identical: 1 shots\n"), "{text}");
    assert!(tree.path("b.th").is_file());
    // The work folder is removed.
    assert_eq!(std::fs::read_dir(tree.path("tmp")).unwrap().count(), 1);
}

/// A project that names a file of the repository by an absolute path, and a Docker image that
/// looks like an option: no comparison.
#[cfg(unix)]
#[test]
fn refuses_absolute_paths_and_a_bad_image() {
    let tree = repository();
    let root = tree.root().display().to_string();
    tree.write(
        "cave.th",
        format!("survey cave\n  input {root}/data/a\nendsurvey\n").as_bytes(),
    );
    let tools = TempTree::new("cli-fake-therion", &[]);
    let therion = fake_therion(&tools, Fake::Same);
    let before = snapshot(&tree);
    let (ok, text) = thkit(
        &tree,
        &[
            "rename-survey",
            "a.cave",
            "b",
            "--compare",
            "thconfig",
            "--therion",
            &therion,
        ],
    );
    assert!(!ok);
    assert!(
        text.ends_with(
            "error: cave.th names a file of the repository by an absolute path: no comparison\n"
        ),
        "{text}"
    );
    assert_eq!(snapshot(&tree), before);

    let tree = repository();
    let root = tree.root().display().to_string();
    tree.write(
        "thconfig",
        format!("source cave.th\nexport map -o {root}/plan.pdf\n").as_bytes(),
    );
    let (ok, text) = thkit(
        &tree,
        &[
            "move",
            "data/a.th",
            "b.th",
            "--compare",
            "thconfig",
            "--therion",
            &therion,
        ],
    );
    assert!(!ok);
    assert!(
        text.ends_with(
            "error: thconfig names a file of the repository by an absolute path: no comparison\n"
        ),
        "{text}"
    );

    let tree = repository();
    let before = snapshot(&tree);
    let (ok, text) = thkit(
        &tree,
        &[
            "move",
            "data/a.th",
            "b.th",
            "--compare",
            "thconfig",
            "--docker-image=-v/:/x",
        ],
    );
    assert!(!ok);
    assert!(
        text.ends_with("error: the Docker image `-v/:/x` is not a name of an image\n"),
        "{text}"
    );
    assert_eq!(snapshot(&tree), before);
}

/// A dry run with a comparison reports the verdict and writes nothing.
#[cfg(unix)]
#[test]
fn a_dry_run_compares_and_writes_nothing() {
    let tree = repository();
    let before = snapshot(&tree);
    let tools = TempTree::new("cli-fake-therion", &[]);
    let therion = fake_therion(&tools, Fake::Same);
    let (ok, text) = thkit(
        &tree,
        &[
            "move",
            "data/a.th",
            "b.th",
            "--dry-run",
            "--compare",
            "thconfig",
            "--therion",
            &therion,
        ],
    );
    assert!(ok, "{text}");
    assert!(text.contains("identical: 1 shots\n"), "{text}");
    assert!(text.ends_with("dry run: nothing written\n"), "{text}");
    assert_eq!(snapshot(&tree), before);
}

/// A link through a link that leads out of the repository: no comparison. A FIFO is not
/// copied, and does not block the comparison.
#[cfg(unix)]
#[test]
fn resolves_links_through_links_and_skips_special_files() {
    let tree = repository();
    tree.write("s/.keep", b"");
    std::os::unix::fs::symlink("..", tree.path("s/d")).unwrap();
    std::os::unix::fs::symlink("d/../..", tree.path("s/l")).unwrap();
    let tools = TempTree::new("cli-fake-therion", &[]);
    let therion = fake_therion(&tools, Fake::Same);
    let (ok, text) = thkit(
        &tree,
        &[
            "move",
            "data/a.th",
            "b.th",
            "--compare",
            "thconfig",
            "--therion",
            &therion,
        ],
    );
    assert!(!ok, "{text}");
    assert!(
        text.ends_with(&format!(
            "error: the link {} leads out of the repository: no comparison\n",
            tree.path("s/l").display()
        )),
        "{text}"
    );

    let tree = repository();
    let status = std::process::Command::new("mkfifo")
        .arg(tree.path("pipe"))
        .status()
        .unwrap();
    assert!(status.success());
    let (ok, text) = thkit(
        &tree,
        &[
            "move",
            "data/a.th",
            "b.th",
            "--compare",
            "thconfig",
            "--therion",
            &therion,
        ],
    );
    assert!(ok, "{text}");
    assert!(text.contains("identical: 1 shots\n"), "{text}");
}

/// `--therion` and `--docker-image` belong to a comparison: without `--compare`, a usage error.
#[test]
fn the_options_of_a_comparison_require_compare() {
    let tree = repository();
    for option in [
        ["--docker-image", "thkit:local"],
        ["--therion", "/usr/bin/therion"],
    ] {
        let output = Command::cargo_bin("thkit")
            .unwrap()
            .current_dir(tree.root())
            .args(["move", "data/a.th", "b.th"])
            .args(option)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(tree.path("data/a.th").is_file());
    }
}

/// A centreline left in the repository does not stand for the one of a Therion that writes
/// nothing.
#[cfg(unix)]
#[test]
fn an_old_centreline_is_not_read() {
    let tree = repository();
    tree.write("thkit-compare.csv", b"From,To,Length(m)\n1@a,2@a,1\n");
    let before = snapshot(&tree);
    let (ok, text) = compared_move(&tree, Fake::Silent);
    assert!(!ok, "{text}");
    assert!(text.contains("Therion fails on the before copy"), "{text}");
    assert_eq!(snapshot(&tree), before);
}

/// A relative `--therion` names a program from the current folder, not from the copy.
#[cfg(unix)]
#[test]
fn a_relative_therion_is_found_from_the_current_folder() {
    let tree = repository();
    let tools = TempTree::new("cli-fake-therion", &[]);
    fake_therion(&tools, Fake::Same);
    let repo = tree.root().display().to_string();
    let (ok, text) = thkit(
        &tools,
        &[
            "move",
            "data/a.th",
            "b.th",
            "--repo",
            &repo,
            "--compare",
            "thconfig",
            "--therion",
            "./therion",
        ],
    );
    assert!(ok, "{text}");
    assert!(text.contains("identical: 1 shots\n"), "{text}");
}

#[cfg(unix)]
#[test]
fn nothing_is_written_outside_the_repository() {
    let outer = TempTree::new(
        "cli-outside",
        &[
            ("repo/thconfig", b"source cave.th\n"),
            (
                "repo/cave.th",
                b"survey cave\n  input ../shared/x\n  input data/a\nendsurvey\n",
            ),
            ("repo/data/a.th", b"survey a\nendsurvey\n"),
            ("shared/x.th", b"survey x\nendsurvey\n"),
        ],
    );
    let repo = outer.path("repo").display().to_string();
    let before = snapshot(&outer);
    // The comparator does not copy a file outside the root: it refuses to change one.
    let tools = TempTree::new("cli-fake-therion", &[]);
    let therion = fake_therion(&tools, Fake::Same);
    let (ok, text) = thkit(
        &outer,
        &[
            "rename-survey",
            "x.cave",
            "y",
            "--repo",
            &repo,
            "--compare",
            "thconfig",
            "--therion",
            &therion,
        ],
    );
    assert!(!ok, "{text}");
    assert!(
        text.contains("lies outside the repository: thkit does not change it"),
        "{text}"
    );
    assert_eq!(snapshot(&outer), before);
    // Without a comparison, and in a dry run, the same refusal.
    for extra in [None, Some("--dry-run")] {
        let mut args = vec!["rename-survey", "x.cave", "y", "--repo", &repo];
        args.extend(extra);
        let (ok, text) = thkit(&outer, &args);
        assert!(!ok, "{text}");
        assert!(
            text.contains("lies outside the repository: thkit does not change it"),
            "{text}"
        );
        assert_eq!(snapshot(&outer), before);
    }
    // A move out of the repository is refused.
    let (ok, text) = thkit(&outer, &["move", "data/a.th", "../a.th", "--repo", &repo]);
    assert!(!ok);
    assert!(
        text.contains("the new path lies outside the repository"),
        "{text}"
    );
    assert_eq!(snapshot(&outer), before);
}
