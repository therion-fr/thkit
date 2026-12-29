//! The paths that a corpus names, and the corpus bounded to its root.

#![allow(clippy::unwrap_used, reason = "tests fail loudly")]

use std::path::Path;
use std::sync::Arc;

use thkit_parser::paths::relative_to;
use thkit_testkit::TempTree;
use thkit_visit::{Corpus, Reference, move_file, references};

/// `file:line:column command name -> target`, with `absent` if the target is not there.
fn shown(references: &[Reference], root: &Path) -> Vec<String> {
    references
        .iter()
        .map(|reference| {
            format!(
                "{}:{}:{} {} {} -> {}{}",
                relative_to(&reference.file, root),
                reference.position.line,
                reference.position.column,
                reference.command,
                reference.name,
                relative_to(&reference.target, root),
                if reference.present { "" } else { " absent" }
            )
        })
        .collect()
}

#[test]
fn lists_every_path_with_its_target() {
    let tree = TempTree::new(
        "references",
        &[
            (
                "a/thconfig",
                b"input ../layout.thc\nsource c.th\nsource gone\nexport map -o out.pdf\n",
            ),
            (
                "layout.thc",
                b"layout l\n  input not-read\n  map-image 0 0 nw logo.png\nendlayout\n",
            ),
            (
                "a/c.th",
                b"survey c\n  input plan\n  input lost\n  import old.3d\n  import lost.3d\n  \
                  surface\n    bitmap \"my photo.jpg\" [0 0 1 1 10 10 2 2]\n  endsurface\n\
                  endsurvey\n",
            ),
            (
                "a/plan.th2",
                b"##XTHERION## xth_me_image_insert {0 1 1.0} {0 {}} {my scan.xvi} 0 {}\n\
                  ##XTHERION## xth_me_image_insert {0 1 1.0} {0 {}} {} 0 {}\n\
                  scrap s1 -sketch ../img/s.png 0 0 -sketch gone.png 0 0\nendscrap\n",
            ),
            ("a/old.3d", b""),
            ("a/my photo.jpg", b""),
            ("a/my scan.xvi", b""),
            ("img/s.png", b""),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let found = references(&corpus).unwrap();
    assert_eq!(
        shown(&found, tree.root()),
        [
            "a/thconfig:1:7 input ../layout.thc -> layout.thc",
            "a/thconfig:2:8 source c.th -> a/c.th",
            "a/thconfig:3:8 source gone -> a/gone absent",
            "layout.thc:3:20 map-image logo.png -> logo.png absent",
            "a/c.th:2:9 input plan -> a/plan.th2",
            "a/c.th:3:9 input lost -> a/lost absent",
            "a/c.th:4:10 import old.3d -> a/old.3d",
            "a/c.th:5:10 import lost.3d -> a/lost.3d absent",
            "a/c.th:7:12 bitmap my photo.jpg -> a/my photo.jpg",
            "a/plan.th2:1:51 xth_me_image_insert my scan.xvi -> a/my scan.xvi",
            "a/plan.th2:3:18 -sketch ../img/s.png -> img/s.png",
            "a/plan.th2:3:43 -sketch gone.png -> a/gone.png absent",
        ]
    );
    assert_eq!(&*found[2].text, "source gone");
    assert_eq!(
        &*found[8].text,
        "    bitmap \"my photo.jpg\" [0 0 1 1 10 10 2 2]"
    );
}

/// The line of a reference is the physical line of the file, in the encoding of the file, as the
/// dry run of a batch gives it.
#[test]
fn gives_the_line_that_a_batch_changes() {
    let tree = TempTree::new(
        "references-line",
        &[
            ("thconfig", b"source c.th\r\n"),
            (
                "c.th",
                b"encoding iso8859-1\r\nsurvey c -title \\\r\n  \"\xe9t\xe9\"\r\n  input \\\r\n    \
                  data/x.th # \xe9t\xe9\r\nendsurvey\r\n",
            ),
            ("data/x.th", b""),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let found = references(&corpus).unwrap();
    let reference = &found[1];
    assert_eq!(reference.name, "data/x.th");
    assert_eq!(
        (reference.position.line, &*reference.text),
        (5, "    data/x.th # été")
    );
    let plan = move_file(&corpus, "data/x.th".as_ref(), "y.th".as_ref())
        .unwrap()
        .plan(&corpus)
        .unwrap();
    let line = plan
        .files
        .iter()
        .find(|file| file.from == reference.file)
        .map(|file| &file.lines[0])
        .unwrap();
    assert_eq!(line.line, reference.position.line);
    assert_eq!(*line.old, *reference.text);
    assert_eq!(line.new, "    y.th # été");
}

/// The texts of the references, each allocation once.
fn distinct_texts(references: &[Reference]) -> Vec<&Arc<str>> {
    let mut texts: Vec<&Arc<str>> = Vec::new();
    for reference in references {
        if !texts.iter().any(|text| Arc::ptr_eq(text, &reference.text)) {
            texts.push(&reference.text);
        }
    }
    texts
}

/// A long line with many paths is kept once, not once for each path.
#[test]
fn the_references_of_a_line_share_its_text() {
    let scrap = format!("scrap s{}", " -sketch a.png 0 0".repeat(3000));
    let drawing = format!("{scrap}\nendscrap\n");
    let tree = TempTree::new(
        "references-shared",
        &[
            ("thconfig", b"source c.th2\n"),
            ("c.th2", drawing.as_bytes()),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let found = references(&corpus).unwrap();
    assert_eq!(found.len(), 3001);
    let texts = distinct_texts(&found);
    assert_eq!(texts.len(), 2);
    assert_eq!(&**texts[0], "source c.th2");
    assert_eq!(**texts[1], *scrap);
}

/// The physical lines that `\` joins keep a text each, shared by the paths of that line only.
#[test]
fn joined_lines_keep_their_own_text() {
    let tree = TempTree::new(
        "references-joined",
        &[
            ("thconfig", b"source c.th2\n"),
            (
                "c.th2",
                b"scrap s -sketch a.png 0 0 -sketch b.png 0 0 \\\n  -sketch c.png 0 0 \
                  -sketch d.png 0 0\nendscrap\n",
            ),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let found = references(&corpus).unwrap();
    let texts: Vec<&str> = found[1..].iter().map(|one| &*one.text).collect();
    let first = "scrap s -sketch a.png 0 0 -sketch b.png 0 0 \\";
    let second = "  -sketch c.png 0 0 -sketch d.png 0 0";
    assert_eq!(texts, [first, first, second, second]);
    assert_eq!(distinct_texts(&found[1..]).len(), 2);
}

/// The last line of a file and the first of the next one have the same number: each reference
/// keeps the text of its own file.
#[test]
fn the_same_line_of_two_files_keeps_two_texts() {
    let tree = TempTree::new(
        "references-files",
        &[
            ("thconfig", b"source a.th\n"),
            ("a.th", b"input b.th # from a\n"),
            ("b.th", b"input c.th # from b\n"),
            ("c.th", b""),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let found = references(&corpus).unwrap();
    let texts: Vec<&str> = found.iter().map(|one| &*one.text).collect();
    assert_eq!(
        texts,
        ["source a.th", "input b.th # from a", "input c.th # from b"]
    );
}

/// The loader follows an `input` in the layout code of a data file: it names a file too.
#[test]
fn lists_the_inclusions_of_layout_code() {
    let tree = TempTree::new(
        "references-code",
        &[
            ("thconfig", b"source c.th\n"),
            (
                "c.th",
                b"layout l\n  code metapost\n    input x\n    input lost\nendlayout\n",
            ),
            ("x.th", b""),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let found = references(&corpus).unwrap();
    assert_eq!(
        shown(&found[1..], tree.root()),
        [
            "c.th:3:11 input x -> x.th",
            "c.th:4:11 input lost -> lost absent"
        ]
    );
    assert_eq!(&*found[1].text, "    input x");
}

/// The search path depends on the project: one inclusion can lead to two files, and be missing
/// in a third project.
#[test]
fn an_inclusion_gives_one_reference_for_each_target() {
    let tree = TempTree::new(
        "references-targets",
        &[
            ("a/thconfig", b"source ../shared/c.th\n"),
            ("a/x.th", b""),
            ("b/thconfig", b"source ../shared/c.th\n"),
            ("b/x.th", b""),
            ("d/thconfig", b"source ../shared/c.th\n"),
            ("e/thconfig", b"source ../shared/c.th\nsource x.th\n"),
            ("e/x.th", b""),
            ("shared/c.th", b"input x\n"),
        ],
    );
    let corpus = Corpus::from_repository(tree.root(), &[]).unwrap();
    let found: Vec<Reference> = references(&corpus)
        .unwrap()
        .into_iter()
        .filter(|reference| reference.name == "x")
        .collect();
    assert_eq!(
        shown(&found, tree.root()),
        [
            "shared/c.th:1:7 input x -> a/x.th",
            "shared/c.th:1:7 input x -> b/x.th",
            "shared/c.th:1:7 input x -> e/x.th",
            "shared/c.th:1:7 input x -> shared/x absent",
        ]
    );
}

/// A bounded corpus reads nothing outside its root, and does not say whether a file exists there.
#[cfg(unix)]
#[test]
fn a_path_outside_the_root_is_absent() {
    let tree = TempTree::new(
        "references-within",
        &[
            ("outside/secret.th", b"survey secret\nendsurvey\n"),
            ("outside/secret.png", b""),
            (
                "depot/thconfig",
                b"source ../outside/secret.th\nsource c.th\n",
            ),
            (
                "depot/c.th",
                b"input linked.th\nscrap s -sketch ../outside/secret.png 0 0 -sketch l.png 0 0\n\
                  endscrap\n",
            ),
        ],
    );
    let root = tree.path("depot");
    for (target, link) in [("secret.th", "linked.th"), ("secret.png", "l.png")] {
        std::os::unix::fs::symlink(tree.path("outside").join(target), root.join(link)).unwrap();
    }
    let corpus = Corpus::from_repository_within(&root, &[]).unwrap();
    assert_eq!(corpus.files.len(), 2);
    let found = references(&corpus).unwrap();
    assert_eq!(found.len(), 5);
    assert_eq!(
        found
            .iter()
            .filter(|reference| reference.present)
            .map(|reference| reference.name.as_str())
            .collect::<Vec<_>>(),
        ["c.th"]
    );
    // Without bounds, the projects read the files outside.
    let corpus = Corpus::from_repository(&root, &[]).unwrap();
    assert_eq!(corpus.files.len(), 4);
}
