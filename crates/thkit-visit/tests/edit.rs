//! Batches on a small corpus: dry run, encoding, moves, writing.

#![allow(clippy::unwrap_used, reason = "tests fail loudly")]

use thkit_parser::tree::Node;
use thkit_testkit::TempTree;
use thkit_visit::{Batch, Corpus, EditError};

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

    let mut batch = Batch::default();
    batch.move_file(&corpus.root.join("part.th"), &corpus.root.join("cave.th"));
    assert_eq!(
        batch.plan(&corpus).unwrap_err().to_string(),
        "cannot move part.th to cave.th: the new path exists"
    );
    let mut batch = Batch::default();
    batch.move_file(&corpus.root.join("none.th"), &corpus.root.join("x.th"));
    assert!(batch.plan(&corpus).is_err());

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
