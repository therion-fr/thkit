//! Git LFS pointers among the files that a compilation reads (rules P-32 to P-35 of
//! `docs/specs/spec-publication.md`).
//!
//! A repository can keep its heavy images in Git LFS. A clone without LFS holds a pointer in the
//! place of each image: a text of a few lines. Therion fails on a pointer with a message that
//! does not name the cause. Before a compilation, the pointers that the project reads are
//! replaced by their files, in the copy only.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use thkit_parser::FileRole;
use thkit_parser::paths::normalize;

use crate::comparator::{CompareError, io};
use crate::corpus::Corpus;
use crate::edit::Plan;
use crate::references::image_args;

/// First line of a pointer, without its line end.
const HEADER: &[u8] = b"version https://git-lfs.github.com/spec/v1";

/// A pointer is smaller than this many bytes (specification of Git LFS).
const MAX_POINTER: u64 = 1024;

/// Variables that `git lfs` does not need and must not receive: the tokens of the commands.
const SECRETS: [&str; 2] = ["NGKARST_TOKEN", "GITEA_TOKEN"];

/// `true` if `bytes` are a Git LFS pointer, not the file itself.
#[must_use]
pub fn is_pointer_text(bytes: &[u8]) -> bool {
    (bytes.len() as u64) < MAX_POINTER
        && bytes.starts_with(HEADER)
        && matches!(bytes.get(HEADER.len()), Some(b'\n' | b'\r'))
        && bytes
            .split(|byte| *byte == b'\n')
            .any(|line| line.starts_with(b"oid sha256:"))
}

/// `true` if the file at `path` is a Git LFS pointer. A file that cannot be read is not one.
#[must_use]
pub fn is_pointer(path: &Path) -> bool {
    let small = std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() < MAX_POINTER);
    small && std::fs::read(path).is_ok_and(|bytes| is_pointer_text(&bytes))
}

/// The files of the repository that the compilation of `thconfig` reads, each once: the
/// configuration and data files, the imports, and the images of `map-image`, `bitmap` and
/// `-sketch`. The second member is `true` for a file that thkit itself reads: a configuration or
/// a data file.
///
/// The background image of a `.th2` file (`XTherion` line) is not in the list: Therion does not
/// read it.
pub(crate) fn inputs(corpus: &Corpus, thconfig: &Path) -> Vec<(PathBuf, bool)> {
    let mut found: Vec<(PathBuf, bool)> = Vec::new();
    let mut add = |path: PathBuf, source: bool| {
        if path.starts_with(&corpus.root) && !found.iter().any(|(known, _)| *known == path) {
            found.push((path, source));
        }
    };
    for project in corpus
        .projects
        .iter()
        .filter(|project| project.thconfig == thconfig)
    {
        for file in &project.files {
            let source = matches!(file.role, FileRole::Config | FileRole::Data);
            add(file.path.clone(), source);
            if !source {
                continue;
            }
            // A file that does not parse names no image that Therion could read.
            let Ok(tree) = corpus.tree(&file.path) else {
                continue;
            };
            let folder = file.path.parent().unwrap_or(&corpus.root);
            for (_, command) in tree.commands() {
                for (_, arg) in image_args(command) {
                    add(normalize(&folder.join(&arg.text)), false);
                }
            }
        }
    }
    found
}

/// Replaces, in each copy of `copies`, the Git LFS pointers that the compilation of `thconfig`
/// reads by their files (rule P-33). `git lfs smudge` runs in the repository: it reads the
/// object from the local store, or downloads it from the remote of the repository. The
/// repository itself does not change. `plan` is the batch already written in some of the copies: a
/// pointer that it moves is replaced at its new path.
///
/// # Errors
///
/// [`CompareError::LfsSource`] if a configuration or data file is a pointer;
/// [`CompareError::Lfs`] if `git lfs` cannot give a file; [`CompareError::Io`] if the file
/// cannot be written in a copy.
pub(crate) fn resolve(
    corpus: &Corpus,
    thconfig: &Path,
    copies: &[&Path],
    plan: Option<&Plan>,
) -> Result<(), CompareError> {
    for (path, source) in inputs(corpus, thconfig) {
        let Ok(relative) = path.strip_prefix(&corpus.root) else {
            continue;
        };
        let moved = plan
            .into_iter()
            .flat_map(|plan| &plan.files)
            .find(|file| file.from == path)
            .and_then(|file| file.to.strip_prefix(&corpus.root).ok());
        if source {
            if is_pointer(&path) {
                return Err(CompareError::LfsSource(corpus.shown(&path)));
            }
            continue;
        }
        let mut content: Option<Vec<u8>> = None;
        for target in copies.iter().flat_map(|copy| {
            std::iter::once(relative)
                .chain(moved)
                .map(|place| copy.join(place))
        }) {
            if !is_pointer(&target) {
                continue;
            }
            if content.is_none() {
                let pointer =
                    std::fs::read(&target).map_err(io(format!("read {}", target.display())))?;
                let bytes = smudge(&corpus.root, relative, &pointer).map_err(|reason| {
                    CompareError::Lfs {
                        file: corpus.shown(&path),
                        reason,
                    }
                })?;
                content = Some(bytes);
            }
            let bytes = content.as_deref().unwrap_or_default();
            std::fs::write(&target, bytes).map_err(io(format!("write {}", target.display())))?;
        }
    }
    Ok(())
}

/// The file that `pointer` stands for, from `git lfs smudge` run in `root`.
fn smudge(root: &Path, relative: &Path, pointer: &[u8]) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(root)
        .args(["lfs", "smudge", "--"])
        .arg(relative)
        // Without a terminal, a question about a password must fail, not wait.
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for secret in SECRETS {
        command.env_remove(secret);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("cannot run `git lfs smudge`: {error}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        // A pointer is smaller than a pipe buffer: the write cannot block. A failure shows in
        // the status of the command.
        let _ = stdin.write_all(pointer);
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("cannot run `git lfs smudge`: {error}"))?;
    let errors = String::from_utf8_lossy(&output.stderr);
    let errors = first_error(&errors);
    if !output.status.success() {
        return Err(if errors.is_empty() {
            format!("`git lfs smudge` ended with {}", output.status)
        } else {
            format!("`git lfs smudge` failed: {errors}")
        });
    }
    // `git lfs smudge` can give the pointer back when it cannot get the object.
    if is_pointer_text(&output.stdout) {
        return Err(if errors.is_empty() {
            "`git lfs smudge` gave the pointer back".to_owned()
        } else {
            format!("`git lfs smudge` gave the pointer back: {errors}")
        });
    }
    Ok(output.stdout)
}

/// The line of the errors of `git lfs` that says the cause: the first one that names an error,
/// or the first one. `git lfs` also writes its progress and the place of its log.
fn first_error(errors: &str) -> &str {
    let mut lines = errors
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let first = lines.clone().next().unwrap_or_default();
    lines
        .find(|line| {
            let line = line.to_ascii_lowercase();
            line.contains("error") || line.contains("fatal")
        })
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use thkit_testkit::tree::TempTree;

    use super::{inputs, is_pointer, is_pointer_text, resolve};
    use crate::comparator::CompareError;
    use crate::corpus::Corpus;

    const POINTER: &[u8] = b"version https://git-lfs.github.com/spec/v1\n\
        oid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\n\
        size 12345\n";

    const THCONFIG: &[u8] = b"source c.th\n\
        layout l\n  map-image 0 0 nw ../logo.png\nendlayout\n\
        export model -o c.lox\n";

    const DATA: &[u8] = b"survey c\n\
        input plan.th2\n\
        import old.3d\n\
        surface\n    bitmap img/photo.jpg [0 0 1 1 10 10 2 2]\n  endsurface\n\
        endsurvey\n";

    const SCRAPS: &[u8] = b"encoding utf-8\n\
        ##XTHERION## xth_me_image_insert {0 1 1.0} {0 {}} scan.png 0 {}\n\
        scrap s1 -sketch sketch.png 0 0\nendscrap\n";

    fn tree(name: &str, more: &[(&str, &[u8])]) -> TempTree {
        let mut files: Vec<(&str, &[u8])> = vec![
            ("a/thconfig", THCONFIG),
            ("a/c.th", DATA),
            ("a/plan.th2", SCRAPS),
        ];
        files.extend_from_slice(more);
        TempTree::new(name, &files)
    }

    #[test]
    fn knows_a_pointer_from_a_file() {
        assert!(is_pointer_text(POINTER));
        assert!(is_pointer_text(
            b"version https://git-lfs.github.com/spec/v1\r\noid sha256:ab\r\nsize 1\r\n"
        ));
        // Another version line, no object, or a file too large for a pointer.
        assert!(!is_pointer_text(
            b"version https://git-lfs.github.com/spec/v10\noid sha256:ab\nsize 1\n"
        ));
        assert!(!is_pointer_text(
            b"version https://git-lfs.github.com/spec/v1\nsize 1\n"
        ));
        assert!(!is_pointer_text(b"\x89PNG\r\n\x1a\n"));
        let mut large = POINTER.to_vec();
        large.resize(2000, b'\n');
        assert!(!is_pointer_text(&large));
        assert!(!is_pointer_text(b""));
    }

    #[test]
    fn keeps_the_line_of_git_lfs_that_says_the_cause() {
        let errors = "Downloading s.png (20 KB)\nError downloading object: s.png (ea2495c)\n\n\
            Errors logged to '/r/.git/lfs/logs/x.log'.\n";
        assert_eq!(
            super::first_error(errors),
            "Error downloading object: s.png (ea2495c)"
        );
        assert_eq!(
            super::first_error("git: 'lfs' is not a git command. See 'git --help'.\n"),
            "git: 'lfs' is not a git command. See 'git --help'."
        );
        assert_eq!(super::first_error(""), "");
    }

    #[test]
    fn reads_a_pointer_on_the_disk() {
        let tree = TempTree::new("lfs-disk", &[("p.png", POINTER), ("i.png", b"\x89PNG")]);
        assert!(is_pointer(&tree.path("p.png")));
        assert!(!is_pointer(&tree.path("i.png")));
        assert!(!is_pointer(&tree.path("absent.png")));
        assert!(!is_pointer(tree.root()));
    }

    #[test]
    fn lists_what_the_compilation_reads_without_the_background_image() {
        let tree = tree("lfs-inputs", &[("a/old.3d", b"x")]);
        let corpus = Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap();
        let found: Vec<(String, bool)> = inputs(&corpus, &tree.path("a/thconfig"))
            .into_iter()
            .map(|(path, source)| (corpus.shown(&path), source))
            .collect();
        let expected = [
            ("a/thconfig", true),
            ("logo.png", false),
            ("a/c.th", true),
            ("a/img/photo.jpg", false),
            ("a/plan.th2", true),
            ("a/sketch.png", false),
            ("a/old.3d", false),
        ];
        for (path, source) in expected {
            assert!(
                found.contains(&(path.to_owned(), source)),
                "{path} in {found:?}"
            );
        }
        assert_eq!(found.len(), expected.len(), "{found:?}");
    }

    #[test]
    fn leaves_a_copy_without_a_pointer_as_it_is() {
        let tree = tree(
            "lfs-none",
            &[("logo.png", b"\x89PNG"), ("a/scan.png", POINTER)],
        );
        let corpus = Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap();
        // The background image is a pointer, and nobody asks for it.
        resolve(&corpus, &tree.path("a/thconfig"), &[tree.root()], None).unwrap();
        assert_eq!(std::fs::read(tree.path("a/scan.png")).unwrap(), POINTER);
    }

    #[test]
    fn names_the_pointer_that_git_lfs_cannot_resolve() {
        // The folder is not a Git repository with this object: `git lfs smudge` fails, or
        // `git lfs` is not installed. Both give the same error.
        let tree = tree("lfs-fail", &[("a/sketch.png", POINTER)]);
        let corpus = Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap();
        let error = resolve(&corpus, &tree.path("a/thconfig"), &[tree.root()], None).unwrap_err();
        assert!(
            matches!(&error, CompareError::Lfs { file, .. } if file == "a/sketch.png"),
            "{error}"
        );
        let message = error.to_string();
        assert!(
            message.starts_with("a/sketch.png is a Git LFS pointer, not the file itself"),
            "{message}"
        );
        assert_eq!(std::fs::read(tree.path("a/sketch.png")).unwrap(), POINTER);
    }

    #[test]
    fn refuses_a_therion_file_that_is_a_pointer() {
        let tree = TempTree::new(
            "lfs-source",
            &[("a/thconfig", b"source c.th\n"), ("a/c.th", POINTER)],
        );
        let corpus = Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap();
        let error = resolve(&corpus, &tree.path("a/thconfig"), &[tree.root()], None).unwrap_err();
        assert!(
            matches!(&error, CompareError::LfsSource(file) if file == "a/c.th"),
            "{error}"
        );
    }

    fn git(root: &std::path::Path, arguments: &[&str]) {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            .args(arguments)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .status()
            .unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    /// A repository whose `a/sketch.png` is in Git LFS, cloned without the LFS files: the
    /// pointer of the clone gets its file from the remote, in the copy only.
    #[test]
    #[ignore = "runs git lfs"]
    fn downloads_the_file_of_a_pointer_into_the_copy() {
        let image: Vec<u8> = (0..5000_u32).flat_map(u32::to_le_bytes).collect();
        let origin = tree("lfs-origin", &[("a/sketch.png", &image)]);
        git(origin.root(), &["init", "-q", "-b", "main"]);
        git(origin.root(), &["lfs", "install", "--local"]);
        git(origin.root(), &["lfs", "track", "*.png"]);
        git(origin.root(), &["add", "."]);
        git(origin.root(), &["commit", "-q", "-m", "c"]);

        let clone = TempTree::new("lfs-clone", &[]);
        let work = clone.root().join("r");
        let status = std::process::Command::new("git")
            .args(["clone", "-q"])
            .arg(origin.root())
            .arg(&work)
            .env("GIT_LFS_SKIP_SMUDGE", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .status()
            .unwrap();
        assert!(status.success());
        assert!(is_pointer(&work.join("a/sketch.png")));

        let corpus = Corpus::load(&work, &[work.join("a/thconfig")]).unwrap();
        let copy = TempTree::new("lfs-copy", &[]);
        let target = copy.root().join("c");
        crate::comparator::copy_tree(&work, &target, (&work, &target), copy.root()).unwrap();
        resolve(&corpus, &work.join("a/thconfig"), &[&target], None).unwrap();
        assert_eq!(std::fs::read(target.join("a/sketch.png")).unwrap(), image);
        // A batch that moves the pointer: the file goes to its new path.
        let plan = crate::move_file(&corpus, "a/sketch.png".as_ref(), "img/s.png".as_ref())
            .unwrap()
            .plan(&corpus)
            .unwrap();
        let after = copy.root().join("after");
        crate::comparator::copy_tree(&work, &after, (&work, &after), copy.root()).unwrap();
        plan.write_under(&after).unwrap();
        resolve(&corpus, &work.join("a/thconfig"), &[&after], Some(&plan)).unwrap();
        assert_eq!(std::fs::read(after.join("img/s.png")).unwrap(), image);
        assert!(!after.join("a/sketch.png").exists());
        // The repository keeps its pointer.
        assert!(is_pointer(&work.join("a/sketch.png")));
    }
}
