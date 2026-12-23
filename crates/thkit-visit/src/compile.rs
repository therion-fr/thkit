//! Compilation of a project for its publication (rules P-04 to P-09 of
//! `docs/specs/spec-publication.md`).
//!
//! The project is compiled in a clean copy of the repository: the exports of the project run, one
//! export of a `.3d` model is added, and the files that Therion wrote are listed. Nothing is
//! written in the repository, and the copy goes away with the [`Compiled`] value.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use thkit_parser::FileRole;
use thkit_parser::paths::normalize;

use crate::comparator::{
    CompareError, Envelope, Therion, check_absolute, copy_tree, io, run_envelope,
};
use crate::corpus::Corpus;
use crate::edit::resolves_under;
use crate::entrances::strip_commands;

/// The configuration that wraps the `thconfig`.
const ENVELOPE: &str = "thkit-compile.thconfig";
/// The `.3d` model that the compilation adds (rule P-06).
pub const MODEL: &str = "thkit-model.3d";

/// A file that Therion wrote during a compilation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// Where the file is, in the copy.
    pub path: PathBuf,
    /// Its path relative to the root of the repository, with `/`.
    pub relative: String,
    /// Its size in bytes.
    pub size: u64,
}

impl Output {
    /// The name of the file.
    #[must_use]
    pub fn name(&self) -> &str {
        self.relative.rsplit('/').next().unwrap_or(&self.relative)
    }
}

/// The result of a compilation: the outputs, which live in a copy that goes away on drop.
#[derive(Debug)]
pub struct Compiled {
    folder: PathBuf,
    /// The files that Therion created or changed, sorted by path.
    pub outputs: Vec<Output>,
}

impl Drop for Compiled {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Compiles projects of a corpus, each in its own copy.
#[derive(Debug)]
pub struct Compiler<'a> {
    corpus: &'a Corpus,
    therion: &'a Therion,
    work: PathBuf,
    count: usize,
}

impl<'a> Compiler<'a> {
    /// A compiler that works under `work`, a folder that the caller removes.
    #[must_use]
    pub fn new(corpus: &'a Corpus, therion: &'a Therion, work: &Path) -> Self {
        Self {
            corpus,
            therion,
            work: work.to_path_buf(),
            count: 0,
        }
    }

    /// Compiles the project of `thconfig`.
    ///
    /// # Errors
    ///
    /// A [`CompareError`] if the project is unknown, writes out of the repository, names a file
    /// of the repository by an absolute path, if a copy fails, or if Therion fails or does not
    /// write the model.
    pub fn compile(&mut self, thconfig: &Path) -> Result<Compiled, CompareError> {
        let corpus = self.corpus;
        let relative = thconfig
            .strip_prefix(&corpus.root)
            .map_err(|_| CompareError::Outside(thconfig.display().to_string()))?
            .to_path_buf();
        let project = corpus
            .projects
            .iter()
            .find(|project| project.thconfig == thconfig)
            .ok_or_else(|| CompareError::NoProject(corpus.shown(thconfig)))?;
        // The outputs stay in the repository: a link or an absolute name could lead out of it.
        let mut folders = Vec::new();
        for export in &project.exports {
            let output = normalize(&export.output);
            if !resolves_under(&corpus.root, &output) {
                return Err(CompareError::Output(export.output.display().to_string()));
            }
            if let Some(parent) = output.parent() {
                folders.push(parent.to_path_buf());
            }
        }
        check_absolute(corpus, thconfig)?;
        self.count += 1;
        let folder = self.work.join(format!("compile-{}", self.count));
        let mut compiled = Compiled {
            folder: folder.clone(),
            outputs: Vec::new(),
        };
        copy_tree(&corpus.root, &folder, (&corpus.root, &folder), &self.work)?;
        crate::lfs::resolve(corpus, thconfig, &[&folder], None)?;
        for file in &project.files {
            if file.role == FileRole::Config {
                strip_commands(corpus, &folder, &file.path, &["system"])?;
            }
        }
        for parent in folders {
            let inside = parent.strip_prefix(&corpus.root).unwrap_or(&parent);
            let target = folder.join(inside);
            std::fs::create_dir_all(&target)
                .map_err(io(format!("create the folder {}", target.display())))?;
        }
        let before = snapshot(&folder)?;
        let envelope = Envelope {
            file: ENVELOPE,
            export: format!("export model -format 3d -output {MODEL}\n"),
            product: MODEL,
            arguments: &[ENVELOPE],
        };
        run_envelope(self.therion, &folder, &relative, "project", &envelope)?;
        let after = snapshot(&folder)?;
        let mut outputs: Vec<Output> = after
            .into_iter()
            .filter(|(path, state)| before.get(path) != Some(state))
            .filter_map(|(path, (size, _))| {
                let shown = path.to_string_lossy().replace('\\', "/");
                let base = path.file_name()?.to_string_lossy().into_owned();
                // The envelope and the console of the run are not outputs of the project.
                if base == ENVELOPE || base.starts_with("thkit-run-") {
                    return None;
                }
                Some(Output {
                    path: folder.join(&path),
                    relative: shown,
                    size,
                })
            })
            .collect();
        outputs.sort_by(|a, b| a.relative.cmp(&b.relative));
        compiled.outputs = outputs;
        Ok(compiled)
    }
}

/// The size and the time of change of each file under `root`, by relative path. Links are not
/// followed.
fn snapshot(root: &Path) -> Result<HashMap<PathBuf, (u64, SystemTime)>, CompareError> {
    let mut found = HashMap::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        let folder = root.join(&relative);
        let entries =
            std::fs::read_dir(&folder).map_err(io(format!("list {}", folder.display())))?;
        for entry in entries {
            let entry = entry.map_err(io(format!("list {}", folder.display())))?;
            let kind = entry
                .file_type()
                .map_err(io(format!("read {}", entry.path().display())))?;
            let path = relative.join(entry.file_name());
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                let metadata = entry
                    .metadata()
                    .map_err(io(format!("read {}", entry.path().display())))?;
                let time = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                found.insert(path, (metadata.len(), time));
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use thkit_testkit::TempTree;

    use super::{Compiler, MODEL};
    use crate::comparator::{CompareError, Therion};
    use crate::corpus::Corpus;

    /// A Therion that checks what it is given and writes a model and a PDF.
    fn fake(folder: &Path, body: &str) -> Therion {
        let script = folder.join("fake-therion");
        std::fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        Therion::Program(script)
    }

    const WORKS: &str = "\
        # The project must not run a program, and its exports are not stripped.\n\
        if grep -qi '^system' thconfig; then echo 'system left' >&2; exit 3; fi\n\
        grep -q '^export map' thconfig || exit 4\n\
        printf 3d > thkit-model.3d\n\
        printf pdf > out/plan.pdf\n\
        printf xvi > out/plan.xvi\n\
        printf log > therion.log\n";

    fn project() -> TempTree {
        TempTree::new(
            "compile",
            &[
                ("a/c.th", b"survey c\nendsurvey\n"),
                (
                    "a/thconfig",
                    b"source c.th\nsystem \"touch ran\"\nexport map -format pdf -output out/plan.pdf\n",
                ),
                ("a/old.txt", b"unchanged"),
            ],
        )
    }

    fn corpus(tree: &TempTree) -> Corpus {
        Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap()
    }

    #[test]
    fn lists_what_therion_wrote_and_leaves_the_repository_alone() {
        let tree = project();
        let work = TempTree::new("compile-work", &[]);
        let corpus = corpus(&tree);
        let therion = fake(work.root(), WORKS);
        let mut compiler = Compiler::new(&corpus, &therion, &work.root().join("w"));
        let result = compiler.compile(&tree.path("a/thconfig")).unwrap();
        let names: Vec<&str> = result
            .outputs
            .iter()
            .map(|output| output.relative.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "a/out/plan.pdf",
                "a/out/plan.xvi",
                "a/therion.log",
                &format!("a/{MODEL}")
            ]
        );
        assert_eq!(result.outputs[0].size, 3);
        assert_eq!(result.outputs[0].name(), "plan.pdf");
        let copy: PathBuf = result.outputs[0].path.clone();
        assert!(copy.is_file());
        // The repository got no file, and the project keeps its command.
        assert!(!tree.path("a/out").exists());
        assert!(!tree.path("a/thkit-compile.thconfig").exists());
        assert!(
            std::fs::read_to_string(tree.path("a/thconfig"))
                .unwrap()
                .contains("system")
        );
        drop(result);
        assert!(!copy.exists(), "the copy goes away with the result");
    }

    #[test]
    fn a_failure_of_therion_gives_its_log() {
        let tree = project();
        let work = TempTree::new("compile-fail", &[]);
        let corpus = corpus(&tree);
        let therion = fake(
            work.root(),
            "printf 'error: no such file\\n' > therion.log; exit 1",
        );
        let mut compiler = Compiler::new(&corpus, &therion, &work.root().join("w"));
        let error = compiler.compile(&tree.path("a/thconfig")).unwrap_err();
        assert!(
            matches!(&error, CompareError::Therion { log, .. } if log.contains("no such file")),
            "{error}"
        );
    }

    #[test]
    fn a_metapost_error_leads_the_message() {
        let tree = project();
        let work = TempTree::new("compile-metapost", &[]);
        let corpus = corpus(&tree);
        let therion = fake(
            work.root(),
            "printf '! Boom.\\nl.1 draw\\n\\ntherion: error -- metapost exit code -- 512\\n' \
             > therion.log; exit 1",
        );
        let mut compiler = Compiler::new(&corpus, &therion, &work.root().join("w"));
        let error = compiler.compile(&tree.path("a/thconfig")).unwrap_err();
        let text = error.to_string();
        assert!(
            text.contains("1 MetaPost error, the first one:\n! Boom.\nl.1 draw\n"),
            "{text}"
        );
        assert!(text.ends_with("metapost exit code -- 512"), "{text}");
    }

    #[test]
    fn a_run_without_the_model_fails() {
        let tree = project();
        let work = TempTree::new("compile-nomodel", &[]);
        let corpus = corpus(&tree);
        let therion = fake(work.root(), "exit 0");
        let mut compiler = Compiler::new(&corpus, &therion, &work.root().join("w"));
        let error = compiler.compile(&tree.path("a/thconfig")).unwrap_err();
        assert!(matches!(error, CompareError::Therion { .. }), "{error}");
    }

    #[test]
    fn a_project_out_of_the_corpus_is_refused() {
        let tree = project();
        let work = TempTree::new("compile-unknown", &[]);
        let corpus = corpus(&tree);
        let therion = fake(work.root(), WORKS);
        let mut compiler = Compiler::new(&corpus, &therion, &work.root().join("w"));
        assert!(matches!(
            compiler.compile(&tree.path("b/thconfig")),
            Err(CompareError::NoProject(_))
        ));
        assert!(matches!(
            compiler.compile(Path::new("/elsewhere/thconfig")),
            Err(CompareError::Outside(_))
        ));
    }

    #[test]
    fn a_run_that_timeout_stopped_says_so() {
        let tree = project();
        let work = TempTree::new("compile-timeout", &[]);
        let corpus = corpus(&tree);
        // The exit code of `timeout` when it stops its command.
        let therion = fake(work.root(), "printf 'old log\\n' > therion.log; exit 124");
        let mut compiler = Compiler::new(&corpus, &therion, &work.root().join("w"));
        let error = compiler.compile(&tree.path("a/thconfig")).unwrap_err();
        assert!(
            matches!(&error, CompareError::Therion { log, .. } if log.contains("more than 10 minutes")),
            "{error}"
        );
    }
}
