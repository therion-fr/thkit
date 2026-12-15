//! Renames of surveys: the definition and the references, in the same file and in others.

#![allow(clippy::unwrap_used, reason = "tests fail loudly")]

use thkit_testkit::TempTree;
use thkit_visit::{Corpus, rename_survey, rename_survey_names};

fn project() -> TempTree {
    TempTree::new(
        "rename",
        &[
            (
                "thconfig",
                b"source cave.th\nselect plan@part.cave\nselect m1@b.part.cave\n",
            ),
            (
                "cave.th",
                b"survey cave -entrance 1@b.part\n  survey part\n    input b.th\n    input b.th2\n  endsurvey part\n\
                  \x20 equate 1@b.part 1@c.part\n  map plan -survey part\n    m1@b.part\n  endmap\n\
                  endsurvey\n",
            ),
            (
                "b.th",
                b"survey b -entrance 1\n  centreline\n    1 2 3 4 5\n    2 3@c 1 2 3\n  \
                  endcentreline\nendsurvey b\nsurvey c\n  centreline\n    3 4@b 1 1 1\n  \
                  endcentreline\nendsurvey\njoin l1@b:end l2@c\n",
            ),
            (
                "b.th2",
                b"##XTHERION## xth_me_image_insert {1 1 1.0} {2 1@b.part.cave} s.xvi 0 {}\n\
                  scrap s1\n  point 1 2 station -name 1@b\nendscrap\nmap m1\n  s1\nendmap\n",
            ),
        ],
    )
}

/// In `survey c`, `4@b` names a survey `b` inside `c`: it does not change.
#[test]
fn renames_the_definition_and_every_reference() {
    let tree = project();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = rename_survey(&corpus, "b.part.cave", "bb")
        .unwrap()
        .plan(&corpus)
        .unwrap();
    plan.write().unwrap();
    assert_eq!(
        tree.read("thconfig"),
        "source cave.th\nselect plan@part.cave\nselect m1@bb.part.cave\n"
    );
    assert_eq!(
        tree.read("cave.th"),
        "survey cave -entrance 1@bb.part\n  survey part\n    input b.th\n    input b.th2\n  \
         endsurvey part\n  \
         equate 1@bb.part 1@c.part\n  map plan -survey part\n    m1@bb.part\n  endmap\nendsurvey\n"
    );
    assert_eq!(
        tree.read("b.th"),
        "survey bb -entrance 1\n  centreline\n    1 2 3 4 5\n    2 3@c 1 2 3\n  \
         endcentreline\nendsurvey bb\nsurvey c\n  centreline\n    3 4@b 1 1 1\n  \
         endcentreline\nendsurvey\njoin l1@bb:end l2@c\n"
    );
    assert_eq!(
        tree.read("b.th2"),
        "##XTHERION## xth_me_image_insert {1 1 1.0} {2 1@bb.part.cave} s.xvi 0 {}\n\
         scrap s1\n  point 1 2 station -name 1@bb\nendscrap\nmap m1\n  s1\nendmap\n"
    );
}

#[test]
fn renames_a_survey_named_by_its_parent() {
    let tree = project();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = rename_survey(&corpus, "part.cave", "zone")
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert_eq!(
        plan.report(),
        "b.th2:1\n  - ##XTHERION## xth_me_image_insert {1 1 1.0} {2 1@b.part.cave} s.xvi 0 {}\n\
         \x20 + ##XTHERION## xth_me_image_insert {1 1 1.0} {2 1@b.zone.cave} s.xvi 0 {}\n\
         cave.th:1\n  - survey cave -entrance 1@b.part\n  + survey cave -entrance 1@b.zone\n\
         cave.th:2\n  -   survey part\n  +   survey zone\n\
         cave.th:5\n  -   endsurvey part\n  +   endsurvey zone\n\
         cave.th:6\n  -   equate 1@b.part 1@c.part\n  +   equate 1@b.zone 1@c.zone\n\
         cave.th:7\n  -   map plan -survey part\n  +   map plan -survey zone\n\
         cave.th:8\n  -     m1@b.part\n  +     m1@b.zone\n\
         thconfig:2\n  - select plan@part.cave\n  + select plan@zone.cave\n\
         thconfig:3\n  - select m1@b.part.cave\n  + select m1@b.zone.cave\n"
    );
}

#[test]
fn refuses_a_name_taken_or_missing() {
    let tree = project();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    assert_eq!(
        rename_survey(&corpus, "b.part.cave", "c")
            .unwrap_err()
            .to_string(),
        "cannot rename the survey b.part.cave to c: a neighbour survey has this name"
    );
    assert_eq!(
        rename_survey(&corpus, "x.cave", "y")
            .unwrap_err()
            .to_string(),
        "cannot rename the survey x.cave to y: the survey does not exist"
    );
    assert_eq!(
        rename_survey(&corpus, "b.part.cave", "a.b")
            .unwrap_err()
            .to_string(),
        "cannot rename the survey b.part.cave to a.b: the new name is not a Therion identifier"
    );
}

/// A Latin-1 byte in a file without `encoding` is not UTF-8: the rename refuses to rewrite the
/// argument that holds it, rather than write U+FFFD in its place.
#[test]
fn refuses_to_rewrite_an_unreadable_byte() {
    let tree = TempTree::new(
        "rename-latin1",
        &[
            ("thconfig", b"source cave.th\n"),
            (
                "cave.th",
                b"survey cave\n  survey b\n    centreline\n      \xe91 2 1 1 1\n    \
                  endcentreline\n  endsurvey\n  survey c\n    centreline\n      1 2 1 1 1\n    \
                  endcentreline\n  endsurvey\n  equate \xe91@b 1@c\nendsurvey\n",
            ),
        ],
    );
    let before = tree.read_bytes("cave.th");
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let error = rename_survey(&corpus, "b.cave", "bb")
        .and_then(|batch| batch.plan(&corpus).map_err(Into::into))
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("the line holds bytes that its encoding cannot read"),
        "{error}"
    );
    assert_eq!(tree.read_bytes("cave.th"), before);
}

/// `unselect` names an object as `select` does.
#[test]
fn renames_in_unselect() {
    let tree = project();
    tree.write(
        "thconfig",
        b"source cave.th\nselect plan@part.cave\nunselect m1@b.part.cave\n",
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = rename_survey(&corpus, "b.part.cave", "bb")
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert!(
        plan.report()
            .contains("thconfig:3\n  - unselect m1@b.part.cave\n  + unselect m1@bb.part.cave\n"),
        "{}",
        plan.report()
    );
}

/// A data file read under two surveys holds one text for both: the rename renames the survey
/// under both, and fixes the references to each full name (rule V-18).
#[test]
fn renames_under_each_survey_that_reads_the_file() {
    let tree = TempTree::new(
        "rename-twice",
        &[
            ("thconfig", b"source cave.th\n"),
            ("x/thconfig", b"source x.th\n"),
            (
                "cave.th",
                b"survey cave\n  survey a\n    input x/x.th\n  endsurvey\n  survey b\n    \
                  input x/x.th\n  endsurvey\n  equate 2@x.a 1@x.b\nendsurvey\n",
            ),
            (
                "x/x.th",
                b"survey x\n  centreline\n    1 2 1 1 1\n  endcentreline\nendsurvey\n",
            ),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = rename_survey(&corpus, "x", "y")
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert_eq!(
        plan.report(),
        "cave.th:8\n  -   equate 2@x.a 1@x.b\n  +   equate 2@y.a 1@y.b\n\
         x/x.th:1\n  - survey x\n  + survey y\n"
    );
    let (_, names) = rename_survey_names(&corpus, "x", "y").unwrap();
    assert_eq!(names, ["x", "x.a.cave", "x.b.cave"]);
}

/// `fix` and the stations of the data lines of a centreline follow the rename (rule V-19).
#[test]
fn renames_in_fix_and_in_the_data_of_a_centreline() {
    let tree = TempTree::new(
        "rename-fix",
        &[
            ("thconfig", b"source cave.th\n"),
            (
                "cave.th",
                b"survey cave\n  input b.th\n  centreline\n    fix 1@b 0 0 0\n    \
                  1@b 3 1 1 1\n  endcentreline\nendsurvey\n",
            ),
            (
                "b.th",
                b"survey b\n  centreline\n    1 2 1 1 1\n  endcentreline\nendsurvey\n",
            ),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = rename_survey(&corpus, "b.cave", "bb")
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert_eq!(
        plan.report(),
        "b.th:1\n  - survey b\n  + survey bb\n\
         cave.th:4\n  -     fix 1@b 0 0 0\n  +     fix 1@bb 0 0 0\n\
         cave.th:5\n  -     1@b 3 1 1 1\n  +     1@bb 3 1 1 1\n"
    );
}

/// Therion 6.4.1 accepts the path of a survey alone in `select`: the rename follows it.
#[test]
fn renames_a_survey_alone_in_select() {
    let tree = project();
    tree.write(
        "thconfig",
        b"source cave.th\nselect b.part.cave\nunselect plan@part.cave\n",
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = rename_survey(&corpus, "b.part.cave", "bb")
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert!(
        plan.report()
            .contains("thconfig:2\n  - select b.part.cave\n  + select bb.part.cave\n"),
        "{}",
        plan.report()
    );
    assert!(
        !plan.report().contains("unselect plan@part.cave"),
        "{}",
        plan.report()
    );
}
