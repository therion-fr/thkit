//! `thkit link-init` and `thkit link-update`: the glue between the repository, the forge, ngkarst
//! and Therion (rules L-10 and L-21 of `docs/specs/spec-liens.md`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use thkit_forge::tracking;
use thkit_forge::{Gitea, Language};
use thkit_ngkarst::{Client, Position};
use thkit_parser::paths::relative_to;
use thkit_parser::scan_repository;
use thkit_parser::tree::{FileKind, parse_file};
use thkit_visit::{Corpus, Exporter, Therion};

use super::clues::declarations;
use super::engine::{Engine, Mode, Summary, UpdateOptions};
use super::{EntranceSource, NoEntrances, ProjectInfo};
use crate::Error;
use crate::config::Config;
use crate::transform::{absolute, work_folder};
use crate::{REVISION, version_text};

/// The options that both commands share.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct Options {
    /// Root of the survey repository.
    #[arg(long, default_value = ".")]
    pub(crate) repo: PathBuf,
    /// Decide and report; write nothing in the issue nor in ngkarst.
    #[arg(long)]
    pub(crate) dry_run: bool,
    /// The Therion program that gives the entrances of the projects: a name found in `PATH`, or
    /// a path relative to the current folder.
    #[arg(long, default_value = "therion", conflicts_with = "docker_image")]
    pub(crate) therion: PathBuf,
    /// Run the Therion of this Docker image.
    #[arg(long, value_name = "IMAGE")]
    pub(crate) docker_image: Option<String>,
}

/// `thkit link-init` has one more option.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct InitArgs {
    #[command(flatten)]
    pub(crate) options: Options,
    /// Language of the tracking issue that this command opens: `fr` or `en`. Default: the key
    /// `language` of `[tracking]` in `.thkit.toml`, else `fr`. An issue that exists keeps its
    /// language.
    #[arg(long, value_name = "LANGUAGE")]
    pub(crate) language: Option<Language>,
}

/// `thkit link-update` has one more option.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct UpdateArgs {
    #[command(flatten)]
    pub(crate) options: Options,
    /// Check every row, not only the rows that changed since the last commit processed.
    #[arg(long)]
    pub(crate) all: bool,
}

/// Runs `link-init`.
///
/// # Errors
///
/// [`Error`] if the repository, the forge, ngkarst or the issue fails, or if a row ends in an
/// error.
pub(crate) fn init(args: &InitArgs, out: &mut dyn Write) -> Result<(), Error> {
    run(
        &args.options,
        args.language,
        &Mode::Init(Vec::new()),
        false,
        out,
    )
}

/// Runs `link-update`.
///
/// # Errors
///
/// [`Error`] as for [`init`], and if Git cannot give the changes since the last commit.
pub(crate) fn update(args: &UpdateArgs, out: &mut dyn Write) -> Result<(), Error> {
    run(
        &args.options,
        None,
        &Mode::Update(UpdateOptions::default()),
        args.all,
        out,
    )
}

fn run(
    options: &Options,
    language: Option<Language>,
    mode: &Mode,
    all: bool,
    out: &mut dyn Write,
) -> Result<(), Error> {
    // First: a pass that fails says which build ran too (rule L-30).
    writeln!(out, "{}", version_text(REVISION))?;
    let config = Config::load(&options.repo)?;
    let language = language.or(config.tracking.language).unwrap_or_default();
    let repository = scan_repository(&options.repo, &config.scan.exclude)?;
    let root = repository.root.clone();
    let projects: Vec<ProjectInfo> = repository
        .projects
        .iter()
        .map(|project| {
            let mut exports: Vec<String> = Vec::new();
            for export in &project.exports {
                if let Some(stem) = export.output.file_stem() {
                    let stem = stem.to_string_lossy().into_owned();
                    if !exports.contains(&stem) {
                        exports.push(stem);
                    }
                }
            }
            // The scan read this file already: a file that cannot be read again declares nothing.
            let declared = parse_file(&project.thconfig, FileKind::Config)
                .map_or_default(|file| declarations(&file));
            ProjectInfo {
                thconfig: relative_to(&project.thconfig, &root),
                exports,
                declared,
            }
        })
        .collect();
    let forge = Gitea::from_env().map_err(tracking::SyncError::from)?;
    let client = Client::from_env(config.ngkarst.url.as_deref())?;
    let head = git_head(&root);
    require_head(head.as_deref(), options.dry_run, &root)?;
    let mode = match mode {
        Mode::Init(_) => {
            // The renames since the last commit belong to `link-update`.
            let last = tracking::read(&forge)?.and_then(|(_, tracking)| tracking.last_commit);
            let renames = match &last {
                Some(last) => changes_since(&root, last)?.renames,
                None => Vec::new(),
            };
            Mode::Init(renames)
        }
        Mode::Update(_) => {
            let last = tracking::read(&forge)?.and_then(|(_, tracking)| tracking.last_commit);
            // The renames come from Git even with `--all`: without them a renamed `thconfig`
            // would look deleted, and its folder would go.
            let options = match &last {
                Some(last) => UpdateOptions {
                    all,
                    ..changes_since(&root, last)?
                },
                None => UpdateOptions {
                    all: true,
                    no_history: true,
                    ..UpdateOptions::default()
                },
            };
            Mode::Update(options)
        }
    };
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
    let corpus = Corpus::from_repository(&root, &config.scan.exclude)?;
    let work = absolute(&work_folder()?)?;
    let result = {
        let mut source = TherionSource {
            exporter: Exporter::new(&corpus, &therion, &work),
            root: root.clone(),
        };
        let mut engine = Engine {
            forge: &forge,
            ngkarst: &client,
            entrances: &mut source,
            repository: forge.repository(),
            language,
            dry_run: options.dry_run,
            exists: &|path| root.join(path).exists(),
        };
        engine.run(&projects, head.as_deref(), &mode)
    };
    let _ = std::fs::remove_dir_all(&work);
    report(out, &result?)
}

/// A Git repository that gives no commit (unsafe directory, no commit yet) would leave the issue
/// without the commit of the pass, and the deletions would stay blocked (rule L-27): the commands
/// stop, except with `--dry-run`.
pub(crate) fn require_head(head: Option<&str>, dry_run: bool, root: &Path) -> Result<(), Error> {
    if head.is_none() && !dry_run && root.join(".git").exists() {
        return Err(Error::Git(
            "cannot read the commit of HEAD (does the repository have a commit, and is it a safe \
             directory?)"
                .to_owned(),
        ));
    }
    Ok(())
}

fn report(out: &mut dyn Write, summary: &Summary) -> Result<(), Error> {
    for line in &summary.lines {
        writeln!(out, "{line}")?;
    }
    if summary.errors > 0 {
        return Err(Error::Links(summary.errors));
    }
    Ok(())
}

/// The entrances of the projects, from the Therion of the repository.
struct TherionSource<'a> {
    exporter: Exporter<'a>,
    root: PathBuf,
}

impl EntranceSource for TherionSource<'_> {
    fn entrances(&mut self, project: &ProjectInfo) -> Result<Vec<Position>, NoEntrances> {
        let thconfig = thkit_parser::paths::normalize(&self.root.join(&project.thconfig));
        self.exporter
            .entrances(&thconfig)
            .map(|entrances| {
                entrances
                    .into_iter()
                    .map(|entrance| Position {
                        latitude: entrance.latitude,
                        longitude: entrance.longitude,
                    })
                    .collect()
            })
            .map_err(|error| match error {
                thkit_visit::CompareError::NotGeoreferenced => NoEntrances::NotGeoreferenced,
                other => NoEntrances::Failed(other.to_string()),
            })
    }
}

/// The commit that the working copy is at, if Git can tell.
pub(crate) fn git_head(root: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()?;
    let head = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (output.status.success() && head.chars().all(|c| c.is_ascii_hexdigit()) && !head.is_empty())
        .then_some(head)
}

/// What Git says changed since `last`, renames included (rule L-24).
pub(crate) fn changes_since(root: &Path, last: &str) -> Result<UpdateOptions, Error> {
    // A checkout behind the last processed commit, or a rewritten history, would read the files
    // that came later as deleted: stop before any folder is deleted (rule L-21).
    let ancestor = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["merge-base", "--is-ancestor", last, "HEAD"])
        .output()?;
    if ancestor.status.code() == Some(1) {
        return Err(Error::Git(format!(
            "the commit {last} (the last commit processed or published, or the base of the branch) is \
             not an ancestor of HEAD: update the checkout, or the history was rewritten"
        )));
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["diff", "-z", "--name-status", "-M90%", "-l0", "--relative"])
        .arg(format!("{last}..HEAD"))
        .output()?;
    if !output.status.success() {
        return Err(Error::Git(format!(
            "cannot read the changes since {last}: {}; fetch the whole history of the repository",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(parse_name_status(&String::from_utf8_lossy(&output.stdout)))
}

/// Reads the output of `git diff -z --name-status -M`: a status, then one path, or two for a
/// rename or a copy.
pub(crate) fn parse_name_status(text: &str) -> UpdateOptions {
    let mut options = UpdateOptions::default();
    let mut fields = text.split('\0').filter(|field| !field.is_empty());
    while let Some(status) = fields.next() {
        match status.chars().next() {
            Some('R') => {
                if let (Some(from), Some(to)) = (fields.next(), fields.next()) {
                    options.renames.push((from.to_owned(), to.to_owned()));
                    options.changed.push(to.to_owned());
                }
            }
            Some('C') => {
                let _ = fields.next();
                if let Some(to) = fields.next() {
                    options.changed.push(to.to_owned());
                }
            }
            Some(_) => {
                if let Some(path) = fields.next() {
                    options.changed.push(path.to_owned());
                }
            }
            None => {}
        }
    }
    options
}

#[cfg(test)]
mod tests {
    use super::{Summary, changes_since, git_head, report, require_head};
    use std::path::Path;
    use std::process::Command;

    fn git(folder: &Path, arguments: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            // The tests do not read the configuration of the developer: no signature, no hook.
            .args(["-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null"])
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .args(arguments)
            .status()
            .unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    #[test]
    fn real_git_gives_the_renames_and_refuses_an_unknown_commit() {
        let folder = std::env::temp_dir().join(format!("thkit-changes-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("zone é")).unwrap();
        git(&folder, &["init", "-q"]);
        let body = "source line\n".repeat(30);
        std::fs::write(folder.join("zone é/a thconfig"), body).unwrap();
        git(&folder, &["add", "."]);
        git(&folder, &["commit", "-q", "-m", "one"]);
        let first = git_head(&folder).unwrap();
        std::fs::create_dir_all(folder.join("zone é")).unwrap();
        git(&folder, &["mv", "zone é/a thconfig", "zone é/b thconfig"]);
        git(&folder, &["commit", "-q", "-m", "two"]);
        let options = changes_since(&folder, &first).unwrap();
        assert_eq!(
            options.renames,
            [(
                "zone é/a thconfig".to_owned(),
                "zone é/b thconfig".to_owned()
            )]
        );
        // A checkout behind the last processed commit is refused.
        let second = git_head(&folder).unwrap();
        git(&folder, &["checkout", "-q", &first]);
        let behind = changes_since(&folder, &second).unwrap_err().to_string();
        assert!(behind.contains("not an ancestor"), "{behind}");
        git(&folder, &["checkout", "-q", "-"]);
        let unknown = "0123456789abcdef0123456789abcdef01234567";
        assert!(changes_since(&folder, unknown).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_row_in_error_gives_an_error_after_the_report() {
        let summary = Summary {
            lines: vec!["zone/a: error: no cavity".to_owned()],
            errors: 1,
            ..Summary::default()
        };
        let mut out = Vec::new();
        let result = report(&mut out, &summary);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "zone/a: error: no cavity\n"
        );
        assert!(matches!(result, Err(crate::Error::Links(1))));
        assert!(report(&mut Vec::new(), &Summary::default()).is_ok());
    }

    #[test]
    fn a_repository_without_a_readable_head_stops_the_commands_but_not_a_dry_run() {
        let folder = std::env::temp_dir().join(format!("thkit-head-{}", std::process::id()));
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        // A Git repository that gives no commit.
        assert!(require_head(None, false, &folder).is_err());
        assert!(require_head(None, true, &folder).is_ok());
        assert!(require_head(Some("0123456789abcdef"), false, &folder).is_ok());
        std::fs::remove_dir_all(&folder).unwrap();
        // A folder that is no Git repository has no commit to write.
        std::fs::create_dir_all(&folder).unwrap();
        assert!(require_head(None, false, &folder).is_ok());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
