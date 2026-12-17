//! `therion-update`: compile the projects that the commits touched, and publish their outputs
//! in the folders of ngkarst (rules P-01 to P-20 of `docs/specs/spec-publication.md`).

use std::io::Write;
use std::path::{Path, PathBuf};

use thkit_forge::Gitea;
use thkit_forge::tracking;
use thkit_ngkarst::Client;
use thkit_parser::paths::{normalize, relative_to};
use thkit_visit::{Compiler, Corpus, Inventory, Therion};

use super::check::Check;
use super::engine::{Engine, Options, Target};
use super::{Build, Built, Produced};
use crate::Error;
use crate::config::Config;
use crate::link::run::{changes_since, git_head, require_head};
use crate::transform::{absolute, work_folder};
use crate::{REVISION, version_text};

/// The options of `thkit therion-update`.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct UpdateArgs {
    /// Root of the survey repository.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,
    /// Compile and report; write nothing in ngkarst nor in the issue.
    #[arg(long)]
    pub(crate) dry_run: bool,
    /// Publish every linked project, not only the projects that changed since the last commit
    /// published.
    #[arg(long)]
    pub(crate) all: bool,
    /// The Therion program: a name found in `PATH`, or a path relative to the current folder.
    #[arg(long, default_value = "therion", conflicts_with = "docker_image")]
    pub(crate) therion: PathBuf,
    /// Run the Therion of this Docker image.
    #[arg(long, value_name = "IMAGE")]
    pub(crate) docker_image: Option<String>,
}

/// The Therion to run, from the options.
pub(crate) fn therion_of(program: &Path, docker_image: Option<&String>) -> Result<Therion, Error> {
    Ok(match docker_image {
        Some(image) => Therion::Docker {
            image: image.clone(),
        },
        // Therion runs in a copy: a path relative to the current folder must not move there.
        None if program.components().count() > 1 => Therion::Program(absolute(program)?),
        None => Therion::Program(program.to_path_buf()),
    })
}

/// The projects of a corpus, with the paths that each reads.
pub(crate) fn targets(corpus: &Corpus) -> Vec<Target> {
    corpus
        .projects
        .iter()
        .map(|project| {
            let thconfig = relative_to(&project.thconfig, &corpus.root);
            let mut watched = vec![thconfig.clone()];
            watched.extend(
                project
                    .files
                    .iter()
                    .map(|file| relative_to(&file.path, &corpus.root)),
            );
            // A file that an inclusion needs and that a commit deleted: its path is a path that
            // Therion tried.
            watched.extend(
                project
                    .missing
                    .iter()
                    .flat_map(|missing| missing.tried.iter())
                    .map(|path| relative_to(path, &corpus.root)),
            );
            watched.extend(
                project
                    .shadowing
                    .iter()
                    .map(|path| relative_to(path, &corpus.root)),
            );
            Target {
                thconfig,
                watched,
                exports: !project.exports.is_empty(),
                counts: None,
            }
        })
        .collect()
}

/// Compiles with Therion, in a copy of the repository.
pub(crate) struct TherionBuild<'a> {
    pub(crate) compiler: Compiler<'a>,
    pub(crate) root: PathBuf,
}

impl Build for TherionBuild<'_> {
    fn compile(&mut self, thconfig: &str) -> Result<Built, String> {
        let path = normalize(&self.root.join(thconfig));
        let compiled = self
            .compiler
            .compile(&path)
            .map_err(|error| error.to_string())?;
        let outputs = compiled
            .outputs
            .iter()
            .map(|output| Produced {
                relative: output.relative.clone(),
                size: output.size,
                path: output.path.clone(),
            })
            .collect();
        Ok(Built {
            outputs,
            _guard: Some(Box::new(compiled)),
        })
    }
}

/// The versions of thkit and of Therion. Therion writes a log where it runs: it gets a folder of
/// its own.
fn versions(therion: &Therion) -> Result<String, Error> {
    let work = absolute(&work_folder()?)?;
    let version = therion.version(&work);
    let _ = std::fs::remove_dir_all(&work);
    let version = version.map_or_else(
        || "therion: unknown version".to_owned(),
        |version| format!("therion {version}"),
    );
    Ok(format!("{}, {version}", version_text(REVISION)))
}

/// Runs `therion-update`.
///
/// # Errors
///
/// [`Error`] if the repository, the forge or ngkarst fails before the projects, or if a project
/// fails.
pub(crate) fn update(args: &UpdateArgs, out: &mut dyn Write) -> Result<(), Error> {
    let therion = therion_of(&args.therion, args.docker_image.as_ref())?;
    // First: a pass that fails says which build ran too (rule P-29).
    writeln!(out, "{}", versions(&therion)?)?;
    let config = Config::load(&args.repo)?;
    let corpus = Corpus::from_repository(&args.repo, &config.scan.exclude)?;
    let root = corpus.root.clone();
    let forge = Gitea::from_env().map_err(tracking::SyncError::from)?;
    let client = Client::from_env(config.ngkarst.url.as_deref())?;
    let head = git_head(&root);
    require_head(head.as_deref(), args.dry_run, &root)?;
    let last = tracking::read(&forge)?.and_then(|(_, tracking)| tracking.last_published);
    let options = match &last {
        // `--all` needs no list of changes, and works on a history that was rewritten.
        Some(last) if args.all => Options {
            all: true,
            since: Some(last.clone()),
            ..Options::default()
        },
        Some(last) => changed_options(&root, last)?,
        None => Options {
            all: true,
            ..Options::default()
        },
    };
    let mut targets = targets(&corpus);
    // The counts only inform: a file that cannot be read stops the compilation, with its reason.
    if let Ok(inventory) = Inventory::of(&corpus) {
        for (target, project) in targets.iter_mut().zip(&corpus.projects) {
            target.counts = Some(inventory.counts(project));
        }
    }
    let work = absolute(&work_folder()?)?;
    let summary = {
        let mut build = TherionBuild {
            compiler: Compiler::new(&corpus, &therion, &work),
            root: root.clone(),
        };
        let mut engine = Engine {
            forge: &forge,
            store: &client,
            build: &mut build,
            repository: forge.repository(),
            language: config.tracking.language.unwrap_or_default(),
            dry_run: args.dry_run,
        };
        engine.run(&targets, head.as_deref(), &options)
    };
    let _ = std::fs::remove_dir_all(&work);
    let summary = summary?;
    for line in &summary.lines {
        writeln!(out, "{line}")?;
    }
    if summary.failed > 0 {
        return Err(Error::Publish(summary.failed));
    }
    Ok(())
}

/// The options of `thkit check-pr`.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct CheckArgs {
    /// Root of the survey repository.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,
    /// Number of the pull request that holds the report.
    #[arg(long)]
    pub(crate) pr: u64,
    /// The commit where the branch of the pull request starts. Default: the common ancestor of
    /// `HEAD` and `origin/$GITHUB_BASE_REF` (`origin/main` if the variable is missing).
    #[arg(long)]
    pub(crate) base: Option<String>,
    /// Show the report; write nothing in the pull request.
    #[arg(long)]
    pub(crate) dry_run: bool,
    /// The Therion program: a name found in `PATH`, or a path relative to the current folder.
    #[arg(long, default_value = "therion", conflicts_with = "docker_image")]
    pub(crate) therion: PathBuf,
    /// Run the Therion of this Docker image.
    #[arg(long, value_name = "IMAGE")]
    pub(crate) docker_image: Option<String>,
}

/// The files that changed since `since`. A file that left its path is a change of the projects
/// that read the old path.
fn changed_options(root: &Path, since: &str) -> Result<Options, Error> {
    let changes = changes_since(root, since)?;
    let mut paths = changes.changed;
    paths.extend(changes.renames.iter().map(|(from, _)| from.clone()));
    Ok(Options {
        all: false,
        since: Some(since.to_owned()),
        changed: paths,
        renames: changes.renames,
    })
}

/// The commit where the branch starts (rule P-21).
fn branch_start(root: &Path, base: Option<&str>) -> Result<String, Error> {
    if let Some(base) = base {
        return Ok(base.to_owned());
    }
    let target = std::env::var("GITHUB_BASE_REF")
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "main".to_owned());
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["merge-base", "HEAD"])
        .arg(format!("origin/{target}"))
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if output.status.success() && !text.is_empty() {
        Ok(text)
    } else {
        Err(Error::Git(format!(
            "cannot find where the branch starts (origin/{target}): fetch the whole history, or \
             give --base"
        )))
    }
}

/// Runs `check-pr`.
///
/// # Errors
///
/// [`Error`] if the repository, Git or the forge fails, or if a project fails its check.
pub(crate) fn check(args: &CheckArgs, out: &mut dyn Write) -> Result<(), Error> {
    let config = Config::load(&args.repo)?;
    let corpus = Corpus::from_repository(&args.repo, &config.scan.exclude)?;
    let root = corpus.root.clone();
    let forge = Gitea::from_env().map_err(tracking::SyncError::from)?;
    let base = branch_start(&root, args.base.as_deref())?;
    let options = changed_options(&root, &base)?;
    let tracking = tracking::read(&forge)?.map(|(_, tracking)| tracking);
    let therion = therion_of(&args.therion, args.docker_image.as_ref())?;
    let work = absolute(&work_folder()?)?;
    let summary = {
        let mut build = TherionBuild {
            compiler: Compiler::new(&corpus, &therion, &work),
            root: root.clone(),
        };
        let mut check = Check {
            forge: &forge,
            build: &mut build,
            root: &root,
            pr: args.pr,
            dry_run: args.dry_run,
        };
        check.run(
            &targets(&corpus),
            tracking.as_ref(),
            git_head(&root).as_deref(),
            &options,
        )
    };
    let _ = std::fs::remove_dir_all(&work);
    for line in &summary.lines {
        writeln!(out, "{line}")?;
    }
    if args.dry_run {
        writeln!(out, "\n{}", summary.report)?;
    }
    if summary.failed > 0 {
        return Err(Error::Check(summary.failed));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use thkit_testkit::TempTree;
    use thkit_visit::Corpus;

    use super::{branch_start, targets};

    #[test]
    fn a_target_watches_its_thconfig_and_the_files_that_it_reads() {
        let tree = TempTree::new(
            "targets",
            &[
                (
                    "a/thconfig",
                    b"source c.th\nexport map -format pdf -output p.pdf\n",
                ),
                ("a/c.th", b"survey c\nendsurvey\n"),
                ("b/thconfig", b"source ../a/c.th\n"),
            ],
        );
        let corpus = Corpus::load(
            tree.root(),
            &[tree.path("a/thconfig"), tree.path("b/thconfig")],
        )
        .unwrap();
        let found = targets(&corpus);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].thconfig, "a/thconfig");
        assert!(found[0].watched.contains(&"a/c.th".to_owned()));
        assert!(found[0].exports);
        // The project `b` reads the file of `a`: a change there touches both.
        assert_eq!(found[1].thconfig, "b/thconfig");
        assert!(found[1].watched.contains(&"a/c.th".to_owned()));
        assert!(!found[1].exports);
    }

    #[test]
    fn the_start_of_the_branch_is_the_base_or_the_common_ancestor() {
        let folder = std::env::temp_dir().join(format!("thkit-base-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // An explicit base is taken as it is.
        assert_eq!(branch_start(&folder, Some("abc")).unwrap(), "abc");
        // Without a Git repository the common ancestor cannot be found: the error says what to do.
        let error = branch_start(&folder, None).unwrap_err().to_string();
        assert!(error.contains("--base"), "{error}");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_deleted_inclusion_still_touches_its_project() {
        // `a/x.th` was deleted: the project cannot find it, and the path that it tried stays
        // watched, so the commit that deleted the file touches the project.
        let tree = TempTree::new("missing", &[("a/thconfig", b"source x\n")]);
        let corpus = Corpus::load(tree.root(), &[tree.path("a/thconfig")]).unwrap();
        let found = targets(&corpus);
        assert!(
            found[0].watched.iter().any(|path| path.starts_with("a/x")),
            "{:?}",
            found[0].watched
        );
    }
}
