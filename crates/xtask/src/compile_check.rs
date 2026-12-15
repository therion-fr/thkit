//! `cargo xtask compile-check <repository>`: local integration test of the compilation that
//! `therion-update` and `check-pr` run, outside the CI. It compiles every project of a survey
//! repository with Therion, in a copy, and lists the projects that do not compile. It needs no
//! forge and no ngkarst, and it writes nothing in the repository.

use std::fmt::Write as _;
use std::path::PathBuf;

use thkit_parser::paths::{normalize, relative_to};
use thkit_visit::{Compiler, Corpus, Therion};

/// Largest file that a folder of ngkarst takes from a service account.
const MAX_SIZE: u64 = 20 * 1_048_576;

/// Options of the task.
pub(crate) struct Options {
    pub(crate) repository: PathBuf,
    pub(crate) exclude: Vec<PathBuf>,
    pub(crate) image: String,
    /// Compile only the projects whose path holds this text.
    pub(crate) only: Option<String>,
}

impl Options {
    pub(crate) fn parse(args: &[&str]) -> Result<Self, String> {
        let mut repository = None;
        let mut exclude = Vec::new();
        let mut image = "thkit:local".to_owned();
        let mut only = None;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .map(|value| (*value).to_owned())
                    .ok_or_else(|| format!("{arg} expects a value"))
            };
            match *arg {
                "--exclude" => exclude.push(PathBuf::from(value()?)),
                "--image" => image = value()?,
                "--only" => only = Some(value()?),
                _ if repository.is_none() && !arg.starts_with('-') => {
                    repository = Some(PathBuf::from(arg));
                }
                _ => return Err(format!("unexpected argument {arg}")),
            }
        }
        let repository = repository.ok_or("a repository is expected")?;
        let repository = std::path::absolute(&repository)
            .map_err(|error| format!("{}: {error}", repository.display()))?;
        Ok(Self {
            repository: normalize(&repository),
            exclude,
            image,
            only,
        })
    }
}

pub(crate) fn run(options: &Options) -> Result<String, String> {
    let corpus = Corpus::from_repository(&options.repository, &options.exclude)
        .map_err(|error| error.to_string())?;
    let therion = Therion::Docker {
        image: options.image.clone(),
    };
    let work = std::env::temp_dir().join(format!("thkit-compile-check-{}", std::process::id()));
    let mut compiler = Compiler::new(&corpus, &therion, &work);
    let mut report = format!(
        "{}: {} projects\n",
        corpus.root.display(),
        corpus.projects.len()
    );
    let mut failures = 0_usize;
    let thconfigs: Vec<PathBuf> = corpus
        .projects
        .iter()
        .map(|project| project.thconfig.clone())
        .collect();
    for thconfig in thconfigs {
        let shown = relative_to(&thconfig, &corpus.root);
        if options
            .only
            .as_ref()
            .is_some_and(|only| !shown.contains(only.as_str()))
        {
            continue;
        }
        match compiler.compile(&thconfig) {
            Ok(done) => {
                let big = done
                    .outputs
                    .iter()
                    .filter(|output| output.size > MAX_SIZE)
                    .map(|output| output.name().to_owned())
                    .collect::<Vec<_>>();
                let _ = write!(report, "ok    {shown}: {} files", done.outputs.len());
                if !big.is_empty() {
                    let _ = write!(report, ", over 20 MB: {}", big.join(", "));
                }
                report.push('\n');
            }
            Err(error) => {
                failures += 1;
                let text = error.to_string();
                // The first line that names an error, else the last line of the log.
                let line = text
                    .lines()
                    .find(|line| line.to_ascii_lowercase().contains("error"))
                    .or_else(|| text.lines().last())
                    .unwrap_or_default();
                let _ = writeln!(report, "FAIL  {shown}: {}", line.trim());
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    let _ = writeln!(report, "{failures} projects do not compile");
    if failures == 0 {
        Ok(report)
    } else {
        Err(report)
    }
}
