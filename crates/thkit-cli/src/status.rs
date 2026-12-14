//! `thkit status`: the projects of the repository and the tracking issue, without any change
//! (rule S-35).

use std::io::Write;
use std::path::Path;

use thkit_forge::tracking::{self, Tracking};
use thkit_forge::{Forge, Gitea, Issue};
use thkit_parser::paths::relative_to;
use thkit_parser::{Project, Repository, scan_repository};

use crate::Error;
use crate::config::{Config, FILE_NAME};

/// Runs the command on the repository at `root`, and writes to `out`.
///
/// # Errors
///
/// [`Error`] if the configuration, a `thconfig`, the forge or the tracking issue fails.
pub(crate) fn run(root: &Path, out: &mut dyn Write) -> Result<(), Error> {
    let config = Config::load(root)?;
    let repository = scan_repository(root, &config.scan.exclude)?;
    write_repository(out, &repository, &config)?;
    let forge = match Gitea::from_env() {
        Ok(forge) => forge,
        Err(error) => {
            writeln!(out, "\ntracking issue: not read ({error})")?;
            return Ok(());
        }
    };
    write_tracking(out, &forge, forge.repository())
}

fn write_repository(
    out: &mut dyn Write,
    repository: &Repository,
    config: &Config,
) -> Result<(), Error> {
    let root = &repository.root;
    writeln!(out, "repository: {}", root.display())?;
    let url = match (
        std::env::var("NGKARST_URL")
            .ok()
            .filter(|url| !url.is_empty()),
        config.ngkarst.url.as_ref().filter(|url| !url.is_empty()),
    ) {
        (Some(url), _) => format!("{url} (NGKARST_URL)"),
        (None, Some(url)) => format!("{url} ({FILE_NAME})"),
        (None, None) => "not set".to_owned(),
    };
    writeln!(out, "ngkarst: {url}")?;
    writeln!(
        out,
        "projects: {}, fragments: {}",
        repository.projects.len(),
        repository.fragments.len()
    )?;
    for fragment in &repository.fragments {
        writeln!(out, "  fragment {}", relative_to(fragment, root))?;
    }
    for project in &repository.projects {
        write_project(out, project, root)?;
    }
    Ok(())
}

fn write_project(out: &mut dyn Write, project: &Project, root: &Path) -> Result<(), Error> {
    writeln!(out, "\n{}", relative_to(&project.thconfig, root))?;
    writeln!(out, "  exports: {}", project.exports.len())?;
    for export in &project.exports {
        let projection = export
            .projection
            .as_deref()
            .map_or_else(String::new, |projection| format!(" {projection}"));
        writeln!(
            out,
            "    {}{projection} {} -> {}{}",
            export.kind.token(),
            export.format.as_deref().unwrap_or("?"),
            relative_to(&export.output, root),
            if export.explicit_output {
                ""
            } else {
                " (default name)"
            }
        )?;
    }
    writeln!(out, "  files: {}", project.files.len())?;
    for file in &project.files {
        writeln!(out, "    {}", relative_to(&file.path, root))?;
    }
    if !project.missing.is_empty() {
        writeln!(out, "  missing: {}", project.missing.len())?;
        for missing in &project.missing {
            writeln!(
                out,
                "    {}:{}: `{}` not found",
                relative_to(&missing.file, root),
                missing.line,
                missing.name
            )?;
            for path in &missing.tried {
                writeln!(out, "      tried {}", relative_to(path, root))?;
            }
        }
    }
    if !project.diagnostics.is_empty() {
        writeln!(out, "  warnings: {}", project.diagnostics.len())?;
        for diagnostic in &project.diagnostics {
            writeln!(
                out,
                "    {}:{}: {}",
                relative_to(&diagnostic.file, root),
                diagnostic.line,
                diagnostic.message
            )?;
        }
    }
    Ok(())
}

fn write_tracking(out: &mut dyn Write, forge: &dyn Forge, repository: &str) -> Result<(), Error> {
    let Some((issue, tracking)) = tracking::read(forge)? else {
        writeln!(out, "\ntracking issue: none in {repository}")?;
        return Ok(());
    };
    write_issue(out, &issue, &tracking)
}

fn write_issue(out: &mut dyn Write, issue: &Issue, tracking: &Tracking) -> Result<(), Error> {
    writeln!(out, "\ntracking issue: #{} {}", issue.number, issue.url)?;
    writeln!(out, "  links: {}", tracking.links.len())?;
    for link in &tracking.links {
        writeln!(
            out,
            "    {}: cavity {}, {}, last run: {}",
            link.thconfig,
            link.cavity
                .as_ref()
                .map_or("not set", |cavity| cavity.uuid.as_str()),
            if link.do_not_publish {
                "not published"
            } else {
                "published"
            },
            link.last_run
        )?;
    }
    writeln!(out, "  proposals: {}", tracking.proposals.len())?;
    for proposal in &tracking.proposals {
        writeln!(
            out,
            "    [{}] {}{}",
            if proposal.accepted { "x" } else { " " },
            proposal.thconfig,
            proposal.text
        )?;
    }
    writeln!(
        out,
        "  last processed commit: {}",
        tracking.last_commit.as_deref().unwrap_or("none")
    )?;
    Ok(())
}
