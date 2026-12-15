//! The traversals and the inventory on a small project.

#![allow(clippy::unwrap_used, reason = "tests fail loudly")]

use thkit_parser::SurveyNode;
use thkit_testkit::TempTree;
use thkit_visit::{Corpus, Inventory, Visitor, walk_surveys};

fn project() -> TempTree {
    TempTree::new(
        "visit",
        &[
            ("thconfig", b"source cave.th\nsource other.th\n"),
            (
                "cave.th",
                b"survey cave\n  survey part\n    input sub/b\n  endsurvey part\nendsurvey\n",
            ),
            (
                "sub/b.th",
                b"survey b\n  centreline\n    1 2 3 4 5\n  endcentreline\nendsurvey\n\
                  input b.th2\n",
            ),
            ("sub/b.th2", b"scrap s1\nendscrap\nmap m1\n  s1\nendmap\n"),
            ("other.th", b"survey other\nendsurvey\n"),
            ("other/thconfig", b"source ../cave.th\n"),
        ],
    )
}

#[test]
fn lists_every_object_with_its_full_name() {
    let tree = project();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    assert_eq!(corpus.projects.len(), 2);
    let objects: Vec<String> = Inventory::of(&corpus)
        .unwrap()
        .objects
        .iter()
        .map(|object| {
            format!(
                "{} {} {}:{}:{}",
                object.kind.token(),
                object.name,
                corpus.shown(&object.file),
                object.position.line,
                object.position.column
            )
        })
        .collect();
    assert_eq!(
        objects,
        [
            "survey cave cave.th:1:8",
            "survey part.cave cave.th:2:10",
            "survey b.part.cave sub/b.th:1:8",
            "scrap s1@part.cave sub/b.th2:1:7",
            "map m1@part.cave sub/b.th2:3:5",
            "survey other other.th:1:8",
        ]
    );
    // Each file appears once, even when two projects read it.
    let mut paths: Vec<String> = corpus
        .files
        .iter()
        .map(|file| corpus.shown(&file.path))
        .collect();
    paths.sort();
    let mut unique = paths.clone();
    unique.dedup();
    assert_eq!(paths, unique);
}

struct Paths(Vec<String>);

impl Visitor for Paths {
    fn survey(&mut self, _: &SurveyNode, path: &[String]) {
        self.0.push(path.join("/"));
    }
}

#[test]
fn walks_the_survey_tree_of_each_project() {
    let tree = project();
    let corpus = Corpus::load(
        tree.root(),
        &[tree.path("thconfig"), tree.path("other/thconfig")],
    )
    .unwrap();
    let mut paths = Paths(Vec::new());
    walk_surveys(&corpus, &mut paths);
    assert_eq!(
        paths.0,
        [
            "cave",
            "cave/part",
            "cave/part/b",
            "other",
            "cave",
            "cave/part",
            "cave/part/b"
        ]
    );
}

#[test]
fn checks_missing_inclusions_and_orphans() {
    let tree = project();
    tree.write("old/lost.th", b"survey lost\nendsurvey\n");
    tree.write("Copie de cave.th", b"survey cave\nendsurvey\n");
    tree.write("other.th", b"survey other\n  input gone\nendsurvey\n");
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let check = thkit_visit::Check::of(&corpus, &[]).unwrap();
    let orphans: Vec<String> = check
        .orphans
        .iter()
        .map(|path| corpus.shown(path))
        .collect();
    assert_eq!(orphans, ["old/lost.th"]);
    let missing: Vec<String> = check
        .missing
        .iter()
        .map(|(thconfig, missing)| format!("{} {}", corpus.shown(thconfig), missing.name))
        .collect();
    assert_eq!(missing, ["thconfig gone"]);
    assert!(check.fails());
    let excluded = thkit_visit::Check::of(&corpus, &["old".into()]).unwrap();
    assert_eq!(excluded.orphans, Vec::<std::path::PathBuf>::new());
}
