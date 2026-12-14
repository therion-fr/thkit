//! The comparator on the samples of Therion. These tests run Therion: they are ignored by
//! default and run by hand with `cargo nextest run -p thkit-visit --run-ignored only`, after
//! `just samples` and `just image` (see `docs/book/src/developpeur/visiteurs.md`).
//!
//! `THKIT_THERION` chooses Therion: `docker:<image>` (default `docker:thkit:local`) or the path
//! of a program.

#![allow(clippy::unwrap_used, reason = "tests fail loudly")]

use std::path::PathBuf;

use thkit_testkit::{TempTree, workspace_root};
use thkit_visit::{Corpus, SurveyRename, Therion, Verdict, compare, move_file, rename_survey};

fn therion() -> Therion {
    let choice = std::env::var("THKIT_THERION").unwrap_or_else(|_| "docker:thkit:local".into());
    match choice.strip_prefix("docker:") {
        Some(image) => Therion::Docker {
            image: image.to_owned(),
        },
        None => Therion::Program(PathBuf::from(choice)),
    }
}

fn basics() -> Corpus {
    let root = workspace_root().join("target/therion/samples/basics");
    Corpus::load(&root, &[root.join("thconfig")]).unwrap()
}

#[test]
#[ignore = "runs Therion"]
fn moving_a_drawing_keeps_the_outputs() {
    let corpus = basics();
    let work = TempTree::new("compare-move", &[]);
    let plan = move_file(
        &corpus,
        "rabbit.th2".as_ref(),
        "drawings/plan/rabbit.th2".as_ref(),
    )
    .unwrap()
    .plan(&corpus)
    .unwrap();
    print!("{}", plan.report());
    let thconfig = corpus.root.join("thconfig");
    let comparison = compare(&corpus, &thconfig, &plan, &[], &therion(), work.root()).unwrap();
    print!("{}", comparison.report());
    assert_eq!(comparison.verdict, Verdict::Identical);
    assert!(comparison.shots > 0);
}

#[test]
#[ignore = "runs Therion"]
fn renaming_a_survey_keeps_the_centreline() {
    let corpus = basics();
    let work = TempTree::new("compare-rename", &[]);
    let plan = rename_survey(&corpus, "rabbit", "lapin")
        .unwrap()
        .plan(&corpus)
        .unwrap();
    print!("{}", plan.report());
    let thconfig = corpus.root.join("thconfig");
    let renames = [SurveyRename::new("rabbit", "lapin")];
    let comparison = compare(&corpus, &thconfig, &plan, &renames, &therion(), work.root()).unwrap();
    print!("{}", comparison.report());
    assert_ne!(comparison.verdict, Verdict::Different);
    assert!(comparison.shots > 0);
}
