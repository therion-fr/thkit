//! The comparator on the samples of Therion. These tests run Therion: they are ignored by
//! default and run by hand with `cargo nextest run -p thkit-visit --run-ignored only`, after
//! `just samples` and `just image` (see `docs/book/src/developpeur/visiteurs.md`).
//!
//! `THKIT_THERION` chooses Therion: `docker:<image>` (default `docker:thkit:local`) or the path
//! of a program. The tests on SCASSE clones need `THKIT_SCASSE`, the folder of the clones.

#![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests fail loudly")]

use std::path::PathBuf;

use thkit_testkit::{TempTree, workspace_root};
use thkit_visit::{
    CompareError, Compiler, Corpus, Exporter, SurveyRename, Therion, Verdict, compare, move_file,
    rename_survey,
};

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

#[test]
#[ignore = "runs Therion"]
fn exports_the_entrances_in_wgs84_and_leaves_the_repository_alone() {
    let data = "encoding utf-8\nsurvey c -title \"C\"\n  centreline\n    cs UTM31\n    \
        fix 0 330000 5070000 500\n    data normal from to length compass clino\n    \
        0 1 10 0 0\n    station 0 \"Entrée\" entrance\n  endcentreline\nendsurvey\n";
    // The exports of the project are removed: the PDF would fail without a layout.
    let config = "source c.th\nexport map -fmt pdf -o plan.pdf\n";
    let tree = TempTree::new(
        "entrances",
        &[
            ("a/c.th", data.as_bytes()),
            ("a/thconfig", config.as_bytes()),
        ],
    );
    let corpus = Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap();
    let work = TempTree::new("entrances-work", &[]);
    let therion = therion();
    let mut exporter = Exporter::new(&corpus, &therion, work.root());
    let entrances = exporter.entrances(&tree.path("a/thconfig")).unwrap();
    assert_eq!(entrances.len(), 1);
    assert_eq!(entrances[0].name, "Entrée");
    assert!((entrances[0].longitude - 0.813_85).abs() < 1e-4);
    assert!((entrances[0].latitude - 45.762_64).abs() < 1e-4);
    // A second project run reuses the copy; the repository got no file.
    assert_eq!(
        exporter.entrances(&tree.path("a/thconfig")).unwrap().len(),
        1
    );
    assert!(!tree.path("a/thkit-entrances.kml").exists());
    assert!(!tree.path("a/thkit-entrances.thconfig").exists());
    assert_eq!(
        std::fs::read_to_string(tree.path("a/thconfig")).unwrap(),
        config
    );
}

#[test]
#[ignore = "runs Therion"]
fn a_project_without_a_coordinate_system_is_not_georeferenced() {
    // Therion 6.4.1 warns `data not georeferenced`, exits with 0 and writes no KML.
    let data = "survey c\n  centreline\n    data normal from to length compass clino\n    \
        0 1 10 0 0\n    station 0 \"E\" entrance\n  endcentreline\nendsurvey\n";
    let tree = TempTree::new(
        "not-georeferenced",
        &[
            ("a/c.th", data.as_bytes()),
            ("a/thconfig", b"source c.th\n"),
        ],
    );
    let corpus = Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap();
    let work = TempTree::new("not-georeferenced-work", &[]);
    let therion = therion();
    let error = Exporter::new(&corpus, &therion, work.root())
        .entrances(&tree.path("a/thconfig"))
        .unwrap_err();
    assert!(matches!(error, CompareError::NotGeoreferenced), "{error}");
}

#[test]
#[ignore = "runs Therion"]
fn compiles_a_public_sample_and_lists_its_outputs() {
    let corpus = basics();
    let work = TempTree::new("compile-basics", &[]);
    let therion = therion();
    let mut compiler = Compiler::new(&corpus, &therion, &work.root().join("w"));
    let thconfig = corpus.root.join("thconfig");
    let result = compiler.compile(&thconfig).unwrap();
    let names: Vec<&str> = result
        .outputs
        .iter()
        .map(thkit_visit::Output::name)
        .collect();
    for expected in [
        "rabbit-plan.pdf",
        "rabbit-plan.svg",
        "rabbit.lox",
        "thkit-model.3d",
    ] {
        assert!(names.contains(&expected), "{expected} in {names:?}");
    }
    // The sample of the repository got no file.
    assert!(!corpus.root.join("thkit-model.3d").exists());
}

/// The model of a compilation, read by its header.
fn model_header(name: &str, thconfig: &str, data: &str) -> thkit_visit::ModelHeader {
    let tree = TempTree::new(
        name,
        &[
            ("a/c.th", data.as_bytes()),
            ("a/thconfig", thconfig.as_bytes()),
        ],
    );
    let corpus = Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap();
    let work = TempTree::new(&format!("{name}-work"), &[]);
    let therion = therion();
    let mut compiler = Compiler::new(&corpus, &therion, &work.root().join("w"));
    let result = compiler.compile(&tree.path("a/thconfig")).unwrap();
    let model = result
        .outputs
        .iter()
        .find(|output| output.name() == thkit_visit::MODEL)
        .unwrap();
    thkit_visit::read_model_header(&std::fs::read(&model.path).unwrap()).unwrap()
}

#[test]
#[ignore = "runs Therion"]
fn the_model_of_a_georeferenced_project_names_its_coordinate_system() {
    let data = "encoding utf-8\nsurvey c -title \"C\"\n  centreline\n    cs EPSG:32631\n    \
        fix 0 330000 5070000 500\n    data normal from to length compass clino\n    \
        0 1 10 0 0\n  endcentreline\nendsurvey\n";
    let header = model_header("header-cs", "source c.th\ncs EPSG:32631\n", data);
    assert_eq!(header.version, "v8");
    // Therion 6.4.1 writes the system in lower case.
    assert_eq!(header.cs.as_deref(), Some("epsg:32631"), "{header:?}");
    assert!(header.has_relief_cs());
}

#[test]
#[ignore = "runs Therion"]
fn the_model_of_a_project_without_a_coordinate_system_has_no_relief() {
    let data = "survey c\n  centreline\n    data normal from to length compass clino\n    \
        0 1 10 0 0\n  endcentreline\nendsurvey\n";
    let header = model_header("header-no-cs", "source c.th\n", data);
    assert_eq!(header.version, "v8");
    assert!(!header.has_relief_cs(), "{header:?}");
}
