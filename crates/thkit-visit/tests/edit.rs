//! Batches on a small corpus: dry run, encoding, moves, writing.

#![allow(clippy::unwrap_used, reason = "tests fail loudly")]

use thkit_parser::tree::Node;
use thkit_testkit::TempTree;
use thkit_visit::{Batch, Corpus, EditError, Plan, PlannedFile};

fn project() -> TempTree {
    TempTree::new(
        "edit",
        &[
            ("thconfig", b"source cave.th\n"),
            (
                "cave.th",
                b"encoding iso8859-1\nsurvey cave -title \"Grotte\"\n  input part.th\nendsurvey\n",
            ),
            ("part.th", b"survey part\nendsurvey\n"),
        ],
    )
}

fn title_arg(corpus: &Corpus) -> thkit_parser::tree::Arg {
    let file = corpus.tree(&corpus.root.join("cave.th")).unwrap();
    let block = file
        .nodes
        .iter()
        .find_map(|node| match node {
            Node::Block(block) => Some(block),
            _ => None,
        })
        .unwrap();
    block.open.args[2].clone()
}

#[test]
fn dry_run_lists_each_line_and_writes_nothing() {
    let tree = project();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let cave = corpus.root.join("cave.th");
    let mut batch = Batch::default();
    batch
        .replace_arg(&cave, &title_arg(&corpus), "Grotte d'été")
        .unwrap();
    batch.move_file(
        &corpus.root.join("part.th"),
        &corpus.root.join("sub/part.th"),
    );
    let plan = batch.plan(&corpus).unwrap();
    assert_eq!(
        plan.report(),
        "move part.th -> sub/part.th\n\
         cave.th:2\n  - survey cave -title \"Grotte\"\n  + survey cave -title \"Grotte d'été\"\n"
    );
    assert_eq!(tree.read("part.th"), "survey part\nendsurvey\n");
    plan.write().unwrap();
    // The new text is written in the encoding of its line.
    let bytes = std::fs::read(&cave).unwrap();
    assert!(bytes.windows(4).any(|window| window == b"\xe9t\xe9\""));
    assert!(!tree.path("part.th").exists());
    assert_eq!(tree.read("sub/part.th"), "survey part\nendsurvey\n");
}

#[test]
fn refuses_what_cannot_be_written() {
    let tree = project();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let cave = corpus.root.join("cave.th");
    let mut batch = Batch::default();
    batch
        .replace_arg(&cave, &title_arg(&corpus), "Jaskinia Łokietka")
        .unwrap();
    assert!(matches!(
        batch.plan(&corpus),
        Err(EditError::Encoding { .. })
    ));
    // windows-1252 decodes `iso8859-1`, but `€` is not a character of ISO-8859-1.
    let mut batch = Batch::default();
    batch
        .replace_arg(&cave, &title_arg(&corpus), "Grotte à 5 €")
        .unwrap();
    assert_eq!(
        batch.plan(&corpus).unwrap_err().to_string(),
        "cave.th:2:20: the encoding iso8859-1 cannot write `\"Grotte à 5 €\"`"
    );
    let mut batch = Batch::default();
    batch
        .replace_arg(&cave, &title_arg(&corpus), "Grotte à")
        .unwrap();
    assert!(batch.plan(&corpus).is_ok());
    // `ascii` holds no accent.
    tree.write(
        "cave.th",
        b"encoding ascii\nsurvey cave -title \"Grotte\"\n  input part.th\nendsurvey\n",
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let mut batch = Batch::default();
    batch
        .replace_arg(&cave, &title_arg(&corpus), "Grotte à")
        .unwrap();
    assert_eq!(
        batch.plan(&corpus).unwrap_err().to_string(),
        "cave.th:2:20: the encoding ascii cannot write `\"Grotte à\"`"
    );

    let mut batch = Batch::default();
    batch.move_file(&corpus.root.join("part.th"), &corpus.root.join("cave.th"));
    assert_eq!(
        batch.plan(&corpus).unwrap_err().to_string(),
        "cannot move part.th to cave.th: the new path exists"
    );
    let mut batch = Batch::default();
    batch.move_file(&corpus.root.join("none.th"), &corpus.root.join("x.th"));
    assert_eq!(
        batch.plan(&corpus).unwrap_err().to_string(),
        "cannot move none.th to x.th: the file is not in the corpus"
    );
    // Two moves to the same path, and one file moved twice.
    let mut batch = Batch::default();
    batch.move_file(&corpus.root.join("part.th"), &corpus.root.join("x.th"));
    batch.move_file(&corpus.root.join("cave.th"), &corpus.root.join("x.th"));
    assert_eq!(
        batch.plan(&corpus).unwrap_err().to_string(),
        "cannot move cave.th to x.th: another file moves to the same path"
    );
    let mut batch = Batch::default();
    batch.move_file(&corpus.root.join("part.th"), &corpus.root.join("x.th"));
    batch.move_file(&corpus.root.join("part.th"), &corpus.root.join("y.th"));
    assert_eq!(
        batch.plan(&corpus).unwrap_err().to_string(),
        "cannot move part.th to y.th: the file moves twice"
    );

    // An empty batch writes nothing.
    assert_eq!(Batch::default().plan(&corpus).unwrap().files, []);
}

/// A link at the place of the temporary file: the write fails, and the target of the link and
/// the file keep their bytes.
#[cfg(unix)]
#[test]
fn never_writes_through_a_link_at_the_temporary_path() {
    let tree = project();
    tree.write("victim.txt", b"keep me\n");
    std::os::unix::fs::symlink(tree.path("victim.txt"), tree.path("part.th.thkit-tmp")).unwrap();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let mut batch = Batch::default();
    batch.insert(&corpus.root.join("part.th"), 0, "# note\n");
    let plan = batch.plan(&corpus).unwrap();
    let error = plan.write().unwrap_err();
    assert!(error.to_string().contains("part.th.thkit-tmp"), "{error}");
    assert_eq!(tree.read("victim.txt"), "keep me\n");
    assert_eq!(tree.read("part.th"), "survey part\nendsurvey\n");
}

/// The new file keeps the permissions of the file that it replaces.
#[cfg(unix)]
#[test]
fn keeps_the_permissions_of_a_file() {
    use std::os::unix::fs::PermissionsExt as _;
    let tree = project();
    let part = tree.path("part.th");
    std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o640)).unwrap();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let mut batch = Batch::default();
    batch.insert(&corpus.root.join("part.th"), 0, "# note\n");
    batch.plan(&corpus).unwrap().write().unwrap();
    assert_eq!(tree.read("part.th"), "# note\nsurvey part\nendsurvey\n");
    let mode = std::fs::metadata(&part).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
}

/// A folder of the repository that links outside it, and a file that is a link: thkit changes
/// neither.
#[cfg(unix)]
#[test]
fn refuses_to_change_through_a_link() {
    let outer = TempTree::new(
        "edit-links",
        &[
            ("repo/thconfig", b"source cave.th\n"),
            (
                "repo/cave.th",
                b"survey cave\n  input shared/x.th\n  input alias.th\nendsurvey\n",
            ),
            ("repo/real.th", b"survey real\nendsurvey\n"),
            ("outside/x.th", b"survey x\nendsurvey\n"),
        ],
    );
    std::os::unix::fs::symlink(outer.path("outside"), outer.path("repo/shared")).unwrap();
    std::os::unix::fs::symlink("real.th", outer.path("repo/alias.th")).unwrap();
    let corpus = Corpus::from_repository(&outer.path("repo"), &[]).unwrap();
    let mut batch = Batch::default();
    batch.insert(&corpus.root.join("shared/x.th"), 0, "# note\n");
    assert_eq!(
        batch.plan(&corpus).unwrap_err().to_string(),
        "shared/x.th lies outside the repository: thkit does not change it"
    );
    let mut batch = Batch::default();
    batch.insert(&corpus.root.join("alias.th"), 0, "# note\n");
    assert_eq!(
        batch.plan(&corpus).unwrap_err().to_string(),
        "alias.th is a symbolic link: thkit does not change it"
    );
    // A move into the linked folder leaves the repository too.
    let mut batch = Batch::default();
    batch.move_file(
        &corpus.root.join("cave.th"),
        &corpus.root.join("shared/cave.th"),
    );
    let error = batch.plan(&corpus).unwrap_err();
    assert!(matches!(error, EditError::Outside(_)), "{error}");
    assert_eq!(outer.read("outside/x.th"), "survey x\nendsurvey\n");
}

/// A file changed since the plan, or a new path taken since the plan: nothing is written.
#[test]
fn refuses_to_write_a_stale_plan() {
    let tree = project();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let mut batch = Batch::default();
    batch.insert(&corpus.root.join("part.th"), 0, "# note\n");
    let plan = batch.plan(&corpus).unwrap();
    tree.write("part.th", b"survey part\n# mine\nendsurvey\n");
    let error = plan.write().unwrap_err();
    assert!(
        error
            .to_string()
            .ends_with("part.th changed since the plan: nothing written")
    );
    assert_eq!(tree.read("part.th"), "survey part\n# mine\nendsurvey\n");

    let mut batch = Batch::default();
    batch.move_file(&corpus.root.join("part.th"), &corpus.root.join("new.th"));
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = batch.plan(&corpus).unwrap();
    tree.write("new.th", b"taken\n");
    let error = plan.write().unwrap_err();
    assert!(
        error
            .to_string()
            .ends_with("new.th exists since the plan: nothing written")
    );
    assert_eq!(tree.read("part.th"), "survey part\n# mine\nendsurvey\n");
}

/// A write that fails removes the folders that it created.
#[test]
fn a_failed_write_removes_the_new_folders() {
    let tree = project();
    tree.write("part.th.thkit-tmp", b"in the way\n");
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let mut batch = Batch::default();
    batch.move_file(
        &corpus.root.join("cave.th"),
        &corpus.root.join("new/deep/cave.th"),
    );
    batch.insert(&corpus.root.join("part.th"), 0, "# note\n");
    let plan = batch.plan(&corpus).unwrap();
    assert!(plan.write().is_err());
    assert!(!tree.path("new").exists());
    assert!(tree.path("cave.th").is_file());
    assert_eq!(tree.read("part.th"), "survey part\nendsurvey\n");
}

/// A plan that names a file outside its root cannot be written under another root.
#[test]
fn a_copy_refuses_a_file_outside_the_root() {
    let tree = project();
    let elsewhere = TempTree::new("edit-elsewhere", &[("x.th", b"x\n")]);
    let copy = TempTree::new("edit-copy", &[]);
    let plan = Plan {
        root: tree.root().to_path_buf(),
        files: vec![PlannedFile {
            from: elsewhere.path("x.th"),
            to: elsewhere.path("x.th"),
            bytes: b"y\n".to_vec(),
            lines: Vec::new(),
            checksum: 0,
        }],
    };
    let error = plan.write_under(copy.root()).unwrap_err();
    assert!(
        error.to_string().contains("lies outside the root"),
        "{error}"
    );
    assert_eq!(elsewhere.read("x.th"), "x\n");
}

/// A path cut by a joined line cannot be rewritten in place: the move is refused.
#[test]
fn refuses_a_path_cut_by_a_joined_line() {
    let tree = project();
    tree.write("cave.th", b"survey cave\n  input pa\\\nrt.th\nendsurvey\n");
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let error =
        thkit_visit::move_file(&corpus, "part.th".as_ref(), "data/part.th".as_ref()).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!(
            "{}:2:9: the argument `part.th` is cut by a joined line",
            tree.path("cave.th").display()
        )
    );
}
