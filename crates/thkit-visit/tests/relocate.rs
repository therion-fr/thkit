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

/// Two drawings that name the same image, one in ISO 8859-1 with CRLF line ends, and a sketch.
fn drawings() -> TempTree {
    TempTree::new(
        "relocate-image",
        &[
            ("thconfig", b"source c.th\n"),
            (
                "c.th",
                b"survey c\n  input plan.th2\n  input sub/coupe.th2\n  import old.3d\nendsurvey\n",
            ),
            (
                "plan.th2",
                b"encoding iso8859-1\r\n\
                  ##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} {img/my sc\xe0n.png} 0 {}\r\n\
                  # \xe9t\xe9\r\n\
                  scrap s1 -sketch \"img/my sc\xe0n.png\" 0 0 -title \"\xe9t\xe9\"\r\nendscrap\r\n",
            ),
            (
                "sub/coupe.th2",
                "encoding utf-8\n\
                 ##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} {../img/my scàn.png} 0 {}\n\
                 ##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} c.xvi 0 {}\n\
                 scrap s2 -sketch other.png 0 0\nendscrap\n"
                    .as_bytes(),
            ),
            ("img/my scàn.png", b"\x89PNG\r\n\x1a\n\x00\xff"),
            ("sub/c.xvi", b"set XVIgrids {1 m}\n"),
            ("old.3d", b"model"),
            ("unnamed.png", b""),
        ],
    )
}

#[test]
fn moves_an_image_that_two_drawings_name() {
    let tree = drawings();
    let before = tree.read_bytes("plan.th2");
    let corpus = Corpus::from_repository_within(tree.root(), &[]).unwrap();
    let plan = move_file(&corpus, "img/my scàn.png".as_ref(), "sub/né 2.png".as_ref())
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert_eq!(
        plan.report(),
        "move img/my scàn.png -> sub/né 2.png\n\
         plan.th2:2\n  \
         - ##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} {img/my scàn.png} 0 {}\n  \
         + ##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} {sub/né 2.png} 0 {}\n\
         plan.th2:4\n  \
         - scrap s1 -sketch \"img/my scàn.png\" 0 0 -title \"été\"\n  \
         + scrap s1 -sketch \"sub/né 2.png\" 0 0 -title \"été\"\n\
         sub/coupe.th2:2\n  \
         - ##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} {../img/my scàn.png} 0 {}\n  \
         + ##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} {né 2.png} 0 {}\n"
    );
    // The dry run writes nothing.
    assert_eq!(tree.read_bytes("plan.th2"), before);
    plan.write().unwrap();
    assert_eq!(
        tree.read_bytes("plan.th2"),
        b"encoding iso8859-1\r\n\
          ##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} {sub/n\xe9 2.png} 0 {}\r\n\
          # \xe9t\xe9\r\n\
          scrap s1 -sketch \"sub/n\xe9 2.png\" 0 0 -title \"\xe9t\xe9\"\r\nendscrap\r\n"
    );
    assert_eq!(
        tree.read_bytes("sub/né 2.png"),
        b"\x89PNG\r\n\x1a\n\x00\xff"
    );
    assert!(!tree.path("img/my scàn.png").exists());

    // Back to its first place: every file has its first bytes again.
    let corpus = Corpus::from_repository_within(tree.root(), &[]).unwrap();
    move_file(&corpus, "sub/né 2.png".as_ref(), "img/my scàn.png".as_ref())
        .unwrap()
        .plan(&corpus)
        .unwrap()
        .write()
        .unwrap();
    assert_eq!(tree.read_bytes("plan.th2"), before);
}

#[test]
fn moves_a_sketch_and_an_import() {
    let tree = drawings();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let report = |from: &str, to: &str| {
        move_file(&corpus, from.as_ref(), to.as_ref())
            .unwrap()
            .plan(&corpus)
            .unwrap()
            .report()
    };
    // A name without a blank stays without braces.
    assert_eq!(
        report("sub/c.xvi", "xvi/c.xvi"),
        "move sub/c.xvi -> xvi/c.xvi\n\
         sub/coupe.th2:3\n  \
         - ##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} c.xvi 0 {}\n  \
         + ##XTHERION## xth_me_image_insert {1 1 1.0} {2 0} ../xvi/c.xvi 0 {}\n"
    );
    assert_eq!(
        report("old.3d", "sub/old.3d"),
        "move old.3d -> sub/old.3d\n\
         c.th:4\n  -   import old.3d\n  +   import sub/old.3d\n"
    );
}

/// `import` in the code of a layout is text: it does not stop the move of a file of that name.
#[test]
fn ignores_an_import_in_layout_code() {
    let tree = TempTree::new(
        "relocate-code",
        &[
            ("thconfig", b"source c.th\n"),
            (
                "c.th",
                b"layout l\n  code metapost\n  import old.3d\nendlayout\nimport old.3d\n",
            ),
            ("old.3d", b"model"),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = move_file(&corpus, "old.3d".as_ref(), "sub/old.3d".as_ref())
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert_eq!(
        plan.report(),
        "move old.3d -> sub/old.3d\n\
         c.th:5\n  - import old.3d\n  + import sub/old.3d\n"
    );
}

#[test]
fn refuses_to_move_a_file_that_nothing_names_or_that_is_absent() {
    let tree = drawings();
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let error = |from: &str, to: &str| match move_file(&corpus, from.as_ref(), to.as_ref()) {
        Ok(batch) => batch.plan(&corpus).unwrap_err().to_string(),
        Err(error) => error.to_string(),
    };
    assert_eq!(
        error("unnamed.png", "a.png"),
        "cannot move unnamed.png to a.png: no project reads or names the file"
    );
    assert_eq!(
        error("sub/other.png", "a.png"),
        "cannot move sub/other.png to a.png: the file does not exist"
    );
    assert_eq!(
        error("sub/c.xvi", "old.3d"),
        "cannot move sub/c.xvi to old.3d: the new path exists"
    );
    assert_eq!(
        error("sub/c.xvi", "../c.xvi"),
        format!(
            "cannot move sub/c.xvi to {}: the new path lies outside the repository",
            tree.root().parent().unwrap().join("c.xvi").display()
        )
    );
    assert_eq!(
        error("sub/c.xvi", "a{.xvi"),
        "XTherion cannot read `../a{.xvi`"
    );
    // A line break in a name would add a command to the files that name it.
    assert!(error("sub/c.xvi", "a\nsource b").ends_with("the new path holds a control character"));
}

#[cfg(unix)]
#[test]
fn refuses_to_move_an_image_through_a_link() {
    let tree = drawings();
    let outer = TempTree::new("relocate-image-outside", &[("other.png", b"secret")]);
    std::os::unix::fs::symlink(outer.path("other.png"), tree.path("sub/other.png")).unwrap();
    let corpus = Corpus::from_repository_within(tree.root(), &[]).unwrap();
    let error = move_file(&corpus, "sub/other.png".as_ref(), "a.png".as_ref())
        .unwrap()
        .plan(&corpus)
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "sub/other.png lies outside the repository: thkit does not change it"
    );
}

/// A drawing moved into the folder of its image, and an image that a layout and a surface name.
#[test]
fn fixes_the_image_paths_of_every_kind() {
    let tree = TempTree::new(
        "relocate-image-kinds",
        &[
            (
                "a/thconfig",
                b"source c.th\nlayout l\n  map-image 0 0 nw ../m.png\nendlayout\n",
            ),
            (
                "a/c.th",
                b"surface\n  bitmap ../m.png [0 0 0 0 1 1 1 1]\nendsurface\n",
            ),
            ("m.png", b""),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let plan = move_file(&corpus, "m.png".as_ref(), "a/my m.png".as_ref())
        .unwrap()
        .plan(&corpus)
        .unwrap();
    assert_eq!(
        plan.report(),
        "move m.png -> a/my m.png\n\
         a/c.th:2\n  -   bitmap ../m.png [0 0 0 0 1 1 1 1]\n  \
         +   bitmap \"my m.png\" [0 0 0 0 1 1 1 1]\n\
         a/thconfig:3\n  -   map-image 0 0 nw ../m.png\n  +   map-image 0 0 nw \"my m.png\"\n"
    );
}

/// The new name of a move can lead outside the root from another folder of the search path. A
/// bounded move does not test that path: the refusal would tell that a file exists there.
#[test]
fn a_bounded_move_does_not_test_a_path_outside() {
    let tree = TempTree::new(
        "relocate-within",
        &[
            ("p/r/thconfig", b"input a/b/l.thc\n"),
            // Therion searches `d/c.th` from `p/r`, then from `p/r/a/b`.
            ("p/r/a/b/l.thc", b"source d/c.th\n"),
            ("p/r/a/b/d/c.th", b"survey c\nendsurvey\n"),
            ("x.th", b"outside\n"),
        ],
    );
    let root = tree.path("p/r");
    let report = |corpus: &Corpus| {
        move_file(corpus, "a/b/d/c.th".as_ref(), "x.th".as_ref())
            .map_err(|error| error.to_string())
            .and_then(|batch| batch.plan(corpus).map_err(|error| error.to_string()))
            .map(|plan| plan.report())
    };
    let bounded = Corpus::from_repository_within(&root, &[]).unwrap();
    assert_eq!(
        report(&bounded).unwrap(),
        "move a/b/d/c.th -> x.th\n\
         a/b/l.thc:1\n  - source d/c.th\n  + source ../../x.th\n"
    );
    let free = Corpus::from_repository(&root, &[]).unwrap();
    assert!(report(&free).unwrap_err().ends_with("x.th first"));
}
