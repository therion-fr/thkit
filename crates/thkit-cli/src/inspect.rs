//! `thkit inspect`: the inventory and the check of the repository, without any change (rule
//! V-27 of `docs/specs/spec-visiteurs.md`).

use std::io::Write;
use std::path::Path;

use thkit_visit::{Check, Corpus, Inventory};

use crate::Error;
use crate::config::Config;

/// Runs the command on the repository at `root`, and writes to `out`.
///
/// # Errors
///
/// [`Error`] if the configuration or a `thconfig` cannot be read, or if a project misses an
/// inclusion.
pub(crate) fn run(root: &Path, out: &mut dyn Write) -> Result<(), Error> {
    let config = Config::load(root)?;
    let corpus = Corpus::from_repository(root, &config.scan.exclude)?;
    writeln!(out, "repository: {}", corpus.root.display())?;
    writeln!(out, "projects: {}", corpus.projects.len())?;
    let inventory = Inventory::of(&corpus)?;
    writeln!(out, "objects: {}", inventory.objects.len())?;
    for object in &inventory.objects {
        writeln!(
            out,
            "  {} {} {}:{}:{}",
            object.kind.token(),
            object.name,
            corpus.shown(&object.file),
            object.position.line,
            object.position.column
        )?;
    }
    let check = Check::of(&corpus, &config.scan.exclude)?;
    writeln!(out, "missing inclusions: {}", check.missing.len())?;
    for (thconfig, missing) in &check.missing {
        writeln!(
            out,
            "  {}: {}:{} `{}`",
            corpus.shown(thconfig),
            corpus.shown(&missing.file),
            missing.line,
            missing.name
        )?;
    }
    writeln!(out, "orphan files: {}", check.orphans.len())?;
    for orphan in &check.orphans {
        writeln!(out, "  {}", corpus.shown(orphan))?;
    }
    if check.fails() {
        return Err(Error::Missing(check.missing.len()));
    }
    Ok(())
}
