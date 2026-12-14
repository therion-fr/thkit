//! Moves of files: the paths that name the file, and the paths that the file holds.

#![allow(clippy::unwrap_used, reason = "tests fail loudly")]

use thkit_parser::read_project;
use thkit_testkit::TempTree;
use thkit_visit::{Corpus, move_file};

fn project() -> TempTree {
    TempTree::new(
        "relocate",
        &[
            ("thconfig", b"source cave.th\n"),
            (
                "cave.th",
                b"survey cave\n  input data/a\n  input data/b\nendsurvey\n",
            ),
            ("data/a.th", b"input ../shared/c.th2\n"),
            ("data/b.th", b"survey b\nendsurvey\n"),
            (
                "shared/c.th2",
                b"##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} scan.jpg 0 {}\n\
                  scrap s1 -sketch \"my scan.jpg\" 0 0\nendscrap\n",
            ),
        ],
    )
}

fn files(tree: &TempTree) -> Vec<String> {
    let project = read_project(&tree.path("thconfig")).unwrap();
    assert!(project.missing.is_empty(), "{:?}", project.missing);
    project
        .files
        .iter()
        .map(|file| thkit_parser::paths::relative_to(&file.path, tree.root()))
        .collect()
}

#[test]
fn moves_a_file_down_two_levels() {
    let tree = project();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = move_file(&corpus, "data/a.th".as_ref(), "deep/x/a.th".as_ref())
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert_eq!(
        plan.report(),
        "move data/a.th -> deep/x/a.th\n\
         cave.th:2\n  -   input data/a\n  +   input deep/x/a\n\
         data/a.th:1\n  - input ../shared/c.th2\n  + input ../../shared/c.th2\n"
    );
    plan.write().unwrap();
    assert_eq!(
        files(&tree),
        [
            "thconfig",
            "cave.th",
            "deep/x/a.th",
            "shared/c.th2",
            "data/b.th"
        ]
    );
}

#[test]
fn moves_a_drawing_with_its_images() {
    let tree = project();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = move_file(&corpus, "shared/c.th2".as_ref(), "c2/deep/c.th2".as_ref())
        .unwrap()
        .plan(&corpus)
        .unwrap();
    plan.write().unwrap();
    assert_eq!(tree.read("data/a.th"), "input ../c2/deep/c.th2\n");
    assert_eq!(
        tree.read("c2/deep/c.th2"),
        "##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} ../../shared/scan.jpg 0 {}\n\
         scrap s1 -sketch \"../../shared/my scan.jpg\" 0 0\nendscrap\n"
    );
    assert_eq!(
        files(&tree),
        [
            "thconfig",
            "cave.th",
            "data/a.th",
            "c2/deep/c.th2",
            "data/b.th"
        ]
    );
}

#[test]
fn refuses_a_move_that_another_file_would_shadow() {
    let tree = project();
    tree.write("data/z", b"not a survey\n");
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let error = move_file(&corpus, "data/b.th".as_ref(), "data/z.th".as_ref()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "cannot move data/b.th to data/z.th: `input data/z` in cave.th would find data/z first"
    );
    let error = move_file(&corpus, "thconfig".as_ref(), "x/thconfig".as_ref()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("a configuration file does not move")
    );
}

#[test]
fn keeps_absolute_names_absolute_and_untouched() {
    let tree = project();
    let root = tree.root().display().to_string();
    tree.write(
        "cave.th",
        format!("survey cave\n  input {root}/data/a\n  input data/b\nendsurvey\n").as_bytes(),
    );
    tree.write(
        "data/a.th",
        format!("input {root}/shared/c.th2\n").as_bytes(),
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    // The moved file names another file by an absolute path: that name does not change.
    let plan = move_file(&corpus, "data/a.th".as_ref(), "x/a.th".as_ref())
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert_eq!(
        plan.report(),
        format!(
            "move data/a.th -> x/a.th\n\
             cave.th:2\n  -   input {root}/data/a\n  +   input {root}/x/a\n"
        )
    );
}

#[test]
fn refuses_a_move_that_would_shadow_another_inclusion() {
    let tree = project();
    // `input c` of `data/b.th` finds `c.th` at the root through the search path. Therion tries
    // the folder `data` first: after a move of `data/a.th` to `data/c.th`, it would find the
    // moved file instead.
    tree.write("data/b.th", b"survey b\nendsurvey\ninput c\n");
    tree.write("c.th", b"survey c\nendsurvey\n");
    tree.write("thconfig", b"source cave.th\n");
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let link = corpus
        .links
        .iter()
        .find(|link| link.name == "c")
        .expect("the inclusion `input c` is resolved");
    let target = corpus.shown(&link.target);
    let error = move_file(&corpus, "data/a.th".as_ref(), "data/c.th".as_ref()).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!(
            "cannot move data/a.th to data/c.th: `input c` in data/b.th would find the moved \
             file before {target}"
        )
    );
}

/// `source` of the `thconfig` names the moved file; the moved file holds a `bitmap` of a surface
/// and a `map-image` of a layout: each path follows.
#[test]
fn fixes_source_bitmap_and_map_image() {
    let tree = TempTree::new(
        "relocate-paths",
        &[
            ("thconfig", b"source cave.th\n"),
            (
                "cave.th",
                b"survey cave\n  surface\n    bitmap img/s.jpg [0 0 0 0 1 1 1 1]\n  \
                  endsurface\nendsurvey\nlayout l\n  map-image 0 0 nw img/m.png\nendlayout\n",
            ),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = move_file(&corpus, "cave.th".as_ref(), "data/cave.th".as_ref())
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert_eq!(
        plan.report(),
        "move cave.th -> data/cave.th\n\
         cave.th:3\n  -     bitmap img/s.jpg [0 0 0 0 1 1 1 1]\n  \
         +     bitmap ../img/s.jpg [0 0 0 0 1 1 1 1]\n\
         cave.th:7\n  -   map-image 0 0 nw img/m.png\n  +   map-image 0 0 nw ../img/m.png\n\
         thconfig:1\n  - source cave.th\n  + source data/cave.th\n"
    );
}

/// A rename in the same folder keeps the paths that the file holds as they are written.
#[test]
fn a_rename_in_the_same_folder_keeps_the_own_paths() {
    let tree = TempTree::new(
        "relocate-rename",
        &[
            ("thconfig", b"source cave.th\n"),
            ("cave.th", b"survey cave\n  input data/a\nendsurvey\n"),
            ("data/a.th2", b"scrap s1 -sketch ./scan.jpg 0 0\nendscrap\n"),
            ("data/a.th", b"input ./a.th2\n"),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = move_file(&corpus, "data/a.th2".as_ref(), "data/b.th2".as_ref())
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert_eq!(
        plan.report(),
        "move data/a.th2 -> data/b.th2\n\
         data/a.th:1\n  - input ./a.th2\n  + input b.th2\n"
    );
}

/// An inclusion not found today would find the moved file: the move is refused.
#[test]
fn refuses_a_move_that_a_missing_inclusion_would_find() {
    let tree = project();
    tree.write(
        "cave.th",
        b"survey cave\n  input data/a\n  input data/b\n  input data/c\nendsurvey\n",
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let error = move_file(&corpus, "data/b.th".as_ref(), "data/c.th".as_ref()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "cannot move data/b.th to data/c.th: `data/c` in cave.th, not found today, would find \
         the moved file"
    );
}
