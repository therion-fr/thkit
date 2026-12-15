//! `thkit move` and `thkit rename-survey`: a transformation of the repository, with a dry run and
//! a comparison by Therion (rules V-12 and V-21 of `docs/specs/spec-visiteurs.md`).

use std::io::Write;
use std::path::{Path, PathBuf};

use thkit_visit::{Batch, Corpus, SurveyRename, Therion, Verdict, compare};

use crate::Error;
use crate::config::Config;

/// What to do with the batch.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct Options {
    /// Root of the survey repository. The paths of the command are relative to it.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,
    /// List the files moved and the lines rewritten; write nothing.
    #[arg(long)]
    pub(crate) dry_run: bool,
    /// Compile this `thconfig` with Therion before and after the change, and write nothing if the
    /// centreline changes.
    #[arg(long, value_name = "THCONFIG")]
    pub(crate) compare: Option<PathBuf>,
    /// The Therion program of the comparison: a name found in `PATH`, or a path relative to the
    /// current folder.
    #[arg(
        long,
        default_value = "therion",
        conflicts_with = "docker_image",
        requires = "compare"
    )]
    pub(crate) therion: PathBuf,
    /// Run the Therion of this Docker image for the comparison.
    #[arg(long, value_name = "IMAGE", requires = "compare")]
    pub(crate) docker_image: Option<String>,
}

/// The transformation.
pub(crate) enum Transform<'a> {
    /// Move a file.
    Move { from: &'a Path, to: &'a Path },
    /// Rename a survey.
    RenameSurvey { full: &'a str, new: &'a str },
}

/// Runs a transformation, and writes the report to `out`.
///
/// # Errors
///
/// [`Error`] if the repository cannot be read, if the transformation is refused, if Therion
/// fails or if the centreline changes.
pub(crate) fn run(
    transform: &Transform<'_>,
    options: &Options,
    out: &mut dyn Write,
) -> Result<(), Error> {
    let config = Config::load(&options.repo)?;
    let corpus = Corpus::from_repository(&options.repo, &config.scan.exclude)?;
    let (batch, renames): (Batch, Vec<SurveyRename>) = match transform {
        Transform::Move { from, to } => {
            let from = absolute(&options.repo.join(from))?;
            let to = absolute(&options.repo.join(to))?;
            (thkit_visit::move_file(&corpus, &from, &to)?, Vec::new())
        }
        Transform::RenameSurvey { full, new } => {
            // The centreline names the survey by each of its full names.
            let (batch, names) = thkit_visit::rename_survey_names(&corpus, full, new)?;
            let renames = names
                .iter()
                .map(|name| SurveyRename::new(name, new))
                .collect();
            (batch, renames)
        }
    };
    let plan = batch.plan(&corpus)?;
    write!(out, "{}", plan.report())?;
    if let Some(thconfig) = &options.compare {
        let therion = match &options.docker_image {
            Some(image) => Therion::Docker {
                image: image.clone(),
            },
            // Therion runs in a copy: a path relative to the current folder must not move there.
            None if options.therion.components().count() > 1 => {
                Therion::Program(absolute(&options.therion)?)
            }
            None => Therion::Program(options.therion.clone()),
        };
        let thconfig = absolute(&options.repo.join(thconfig))?;
        // Absolute: Docker reads a relative path as the name of a volume.
        let work = absolute(&work_folder()?)?;
        let result = compare(&corpus, &thconfig, &plan, &renames, &therion, &work);
        let _ = std::fs::remove_dir_all(&work);
        let comparison = result?;
        write!(out, "{}", comparison.report())?;
        if comparison.verdict == Verdict::Different {
            return Err(Error::Different);
        }
    }
    if options.dry_run {
        writeln!(out, "dry run: nothing written")?;
    } else {
        plan.write()?;
        writeln!(out, "written: {} files", plan.files.len())?;
    }
    Ok(())
}

/// A new folder for the copies of the comparator, created by this process alone: its name is not
/// known in advance, the creation fails if it exists, and only the user can open it.
pub(crate) fn work_folder() -> Result<PathBuf, Error> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    let mut last = None;
    for attempt in 0..16_u32 {
        let mut hasher = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&(std::process::id(), attempt), &mut hasher);
        std::hash::Hash::hash(&std::time::SystemTime::now(), &mut hasher);
        // `RandomState` holds random keys: the name cannot be guessed.
        let random = std::hash::BuildHasher::hash_one(
            &std::collections::hash_map::RandomState::new(),
            std::hash::Hasher::finish(&hasher),
        );
        let folder = std::env::temp_dir().join(format!("thkit-compare-{random:016x}"));
        match builder.create(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => last = Some(error),
            Err(error) => return Err(error.into()),
        }
    }
    Err(last
        .unwrap_or_else(|| std::io::Error::other("cannot create a work folder"))
        .into())
}

pub(crate) fn absolute(path: &Path) -> Result<PathBuf, Error> {
    Ok(thkit_parser::paths::normalize(&std::path::absolute(path)?))
}
