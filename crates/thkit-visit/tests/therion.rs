//! The comparator on the samples of Therion. These tests run Therion: they are ignored by
//! default and run by hand with `cargo nextest run -p thkit-visit --run-ignored only`, after
//! `just samples` and `just image` (see `docs/book/src/developpeur/visiteurs.md`).
//!
//! `THKIT_THERION` chooses Therion: `docker:<image>` (default `docker:thkit:local`) or the path
//! of a program. The tests on SCASSE clones need `THKIT_SCASSE`, the folder of the clones.

#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests fail loudly")]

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
    assert_eq!(comparison.verdict, Verdict::SameCentreline);
    assert!(comparison.shots > 0);
}

/// A clone of a SCASSE repository: `THKIT_SCASSE` names the folder that holds the clones.
fn scasse(repository: &str) -> Corpus {
    let clones =
        std::env::var("THKIT_SCASSE").expect("THKIT_SCASSE names the folder of the SCASSE clones");
    let root = PathBuf::from(clones).join(repository);
    Corpus::from_repository(&root, &[]).unwrap()
}

/// Runs a batch and the comparator on one project of a clone, and checks the verdict.
fn trial(
    corpus: &Corpus,
    thconfig: &str,
    batch: &thkit_visit::Batch,
    renames: &[SurveyRename],
) -> Verdict {
    let work = TempTree::new("compare-scasse", &[]);
    let plan = batch.plan(corpus).unwrap();
    let thconfig = corpus.root.join(thconfig);
    let comparison = compare(corpus, &thconfig, &plan, renames, &therion(), work.root()).unwrap();
    print!("{}", comparison.report());
    assert!(comparison.shots > 0);
    comparison.verdict
}

#[test]
#[ignore = "runs Therion on a SCASSE clone"]
fn sous_dine_flt19() {
    let corpus = scasse("sous-dine");
    let thconfig = "zone-2/FLT19/cavite.thconfig";
    for (from, to) in [
        (
            "zone-2/FLT19/data/topo20140523.th",
            "zone-2/FLT19/data/2014/mai/topo20140523.th",
        ),
        (
            "zone-2/FLT19/data/plan-mai-2014.th2",
            "zone-2/FLT19/plans/2014/mai.th2",
        ),
    ] {
        let batch = move_file(&corpus, from.as_ref(), to.as_ref()).unwrap();
        assert_eq!(trial(&corpus, thconfig, &batch, &[]), Verdict::Identical);
    }
    let batch = rename_survey(&corpus, "topo19800629.FLT19", "topo1980").unwrap();
    let renames = [SurveyRename::new("topo19800629.FLT19", "topo1980")];
    assert_eq!(
        trial(&corpus, thconfig, &batch, &renames),
        Verdict::SameCentreline
    );
}

#[test]
#[ignore = "runs Therion on a SCASSE clone"]
fn bertrand_paccot() {
    let corpus = scasse("bertrand_2008_2023");
    let thconfig = "GLIERES/Tanne a Paccot/paccot.thconfig";
    let batch = move_file(
        &corpus,
        "GLIERES/Tanne a Paccot/th/12-confiserie_data.th".as_ref(),
        "GLIERES/Tanne a Paccot/th/donnees 2/confiserie.th".as_ref(),
    )
    .unwrap();
    assert_eq!(trial(&corpus, thconfig, &batch, &[]), Verdict::Identical);
    let batch = rename_survey(&corpus, "artisanat.paccot", "artisans").unwrap();
    let renames = [SurveyRename::new("artisanat.paccot", "artisans")];
    assert_eq!(
        trial(&corpus, thconfig, &batch, &renames),
        Verdict::SameCentreline
    );
}
