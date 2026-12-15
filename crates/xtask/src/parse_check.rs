//! `cargo xtask parse-check <repository>`: campaign of the structural parser on a repository of
//! Therion projects (rules P-11 and P-19 of `docs/specs/spec-parseur.md`).
//!
//! Every file that a project reads is parsed with the kind that its role gives (configuration or
//! data). The tree, written back, must give the file unchanged, and the bytes of each argument
//! must read back as its text. The task lists every diagnostic;
//! with `--strict`, an error diagnostic fails the campaign too.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use thkit_parser::paths::{normalize, relative_to};
use thkit_parser::tree::{FileKind, Severity, parse_file};
use thkit_parser::{FileRole, scan_repository};

/// Options of the task.
pub(crate) struct Options {
    repository: PathBuf,
    exclude: Vec<PathBuf>,
    strict: bool,
}

impl Options {
    pub(crate) fn parse(args: &[&str]) -> Result<Self, String> {
        let mut repository = None;
        let mut exclude = Vec::new();
        let mut strict = false;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match *arg {
                "--exclude" => exclude.push(PathBuf::from(
                    args.next().ok_or("--exclude expects a folder")?,
                )),
                "--strict" => strict = true,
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
            strict,
        })
    }
}

pub(crate) fn run(options: &Options) -> Result<String, String> {
    let repository = scan_repository(&options.repository, &options.exclude)
        .map_err(|error| error.to_string())?;
    let mut kinds = BTreeMap::new();
    for project in &repository.projects {
        for file in &project.files {
            let kind = match file.role {
                FileRole::Config | FileRole::Init => FileKind::Config,
                FileRole::Data => FileKind::Data,
                FileRole::Import => continue,
            };
            kinds.entry(file.path.clone()).or_insert(kind);
        }
    }
    let mut report = String::new();
    let (mut changed, mut errors, mut warnings) = (0, 0, 0);
    for (path, kind) in &kinds {
        let shown = relative_to(path, &repository.root);
        let file = match parse_file(path, *kind) {
            Ok(file) => file,
            Err(error) => {
                let _ = writeln!(report, "{shown}: cannot read: {error}");
                changed += 1;
                continue;
            }
        };
        // A file counts once, whatever the number of its faults.
        let mut faulty = false;
        if file.write() != file.bytes {
            faulty = true;
            let _ = writeln!(report, "{shown}: the tree does not give the file back");
        }
        for position in file.span_mismatches() {
            faulty = true;
            let _ = writeln!(
                report,
                "{shown}:{}:{}: the bytes of the argument do not read back as its text",
                position.line, position.column
            );
        }
        changed += usize::from(faulty);
        for diagnostic in &file.diagnostics {
            let level = match diagnostic.severity {
                Severity::Error => {
                    errors += 1;
                    "error"
                }
                Severity::Warning => {
                    warnings += 1;
                    "warning"
                }
            };
            let _ = writeln!(
                report,
                "{shown}:{}:{}: {level}: {}",
                diagnostic.position.line, diagnostic.position.column, diagnostic.message
            );
        }
    }
    let _ = writeln!(
        report,
        "{}: {} files, {} given back unchanged, {errors} errors, {warnings} warnings",
        repository.root.display(),
        kinds.len(),
        kinds.len() - changed,
    );
    if changed == 0 && (errors == 0 || !options.strict) {
        Ok(report)
    } else {
        Err(report)
    }
}
