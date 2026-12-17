//! The pass of `check-pr` (rules P-21 to P-26 of `docs/specs/spec-publication.md`).
//!
//! The pass compiles the projects that the pull request touches. It writes nothing in ngkarst. It
//! fails if a compilation fails or a versioned `.xvi` file is stale, and it keeps one report in
//! one comment of the pull request.

use std::fmt::Write as _;
use std::path::Path;

use thkit_forge::Forge;
use thkit_forge::tracking::Tracking;

use super::engine::{Options, Target, code_safe, excerpt, fenced, headline, touched, truncated};
use super::{Build, outputs};
use crate::link::clues::plain;

/// Marker of the report on the pull request.
pub(crate) const MARKER: &str = "<!-- thkit:check-pr -->";

/// What a pass did.
#[derive(Debug, Default)]
pub(crate) struct Summary {
    /// One line per project, for the terminal.
    pub(crate) lines: Vec<String>,
    /// Projects whose check fails (rules P-22 and P-23).
    pub(crate) failed: usize,
    /// Warnings (rule P-24).
    pub(crate) warnings: usize,
    /// The report of the comment (rule P-25).
    pub(crate) report: String,
}

/// The pass.
pub(crate) struct Check<'a> {
    pub(crate) forge: &'a dyn Forge,
    pub(crate) build: &'a mut dyn Build,
    /// Root of the repository: the versioned `.xvi` files are there.
    pub(crate) root: &'a Path,
    /// Number of the pull request.
    pub(crate) pr: u64,
    /// Show the report; write nothing (rule P-26).
    pub(crate) dry_run: bool,
}

/// What the link of a project says (rule P-25).
fn link_text(tracking: Option<&Tracking>, thconfig: &str) -> (String, bool) {
    let Some(link) =
        tracking.and_then(|tracking| tracking.links.iter().find(|link| link.thconfig == thconfig))
    else {
        return ("no row in the tracking issue".to_owned(), false);
    };
    if link.do_not_publish {
        ("not published".to_owned(), true)
    } else if let Some(cavity) = &link.cavity {
        (format!("cavity `{}`", code_safe(&cavity.uuid)), true)
    } else {
        ("no cavity yet".to_owned(), false)
    }
}

impl Check<'_> {
    /// Runs the pass.
    ///
    /// A project that fails goes in the report; a comment that cannot be written is a warning.
    pub(crate) fn run(
        &mut self,
        targets: &[Target],
        tracking: Option<&Tracking>,
        head: Option<&str>,
        options: &Options,
    ) -> Summary {
        let mut summary = Summary::default();
        let commit = head.map_or_else(String::new, |head| {
            format!(" at `{}`", head.chars().take(8).collect::<String>())
        });
        let mut report = format!("{MARKER}\n### check-pr{commit}\n\n");
        let mut checked = 0_usize;
        for target in targets.iter().filter(|target| touched(target, options)) {
            checked += 1;
            let (link, settled) = link_text(tracking, &target.thconfig);
            let name = code_safe(&target.thconfig);
            let mut notes: Vec<String> = Vec::new();
            let mut warned = false;
            let (compiled, failed, details) = match self.build.compile(&target.thconfig) {
                Ok(built) => {
                    let stale = self.stale(&built.outputs);
                    for path in &stale {
                        notes.push(format!("stale `.xvi`: `{}`", code_safe(path)));
                    }
                    let plan = outputs::inspect(&target.thconfig, &built.outputs);
                    if plan.relief_missing {
                        warned = true;
                        notes.push(
                            "warning: the relief will not apply: the model has no EPSG or ESRI \
                             coordinate system"
                                .to_owned(),
                        );
                    }
                    for discard in &plan.discard {
                        notes.push(format!(
                            "would be discarded: `{}` ({})",
                            code_safe(&discard.name),
                            discard.reason
                        ));
                    }
                    ("compiled".to_owned(), !stale.is_empty(), String::new())
                }
                Err(error) => {
                    let first = plain(&headline(&error));
                    (
                        format!("compile fails: {}", first.trim()),
                        true,
                        fenced(&excerpt(&error)),
                    )
                }
            };
            if target.exports && !settled {
                warned = true;
                notes.push("warning: the project has an export and no link".to_owned());
            }
            let _ = writeln!(report, "- `{name}`: {compiled}; link: {link}");
            for note in &notes {
                let _ = writeln!(report, "  - {note}");
            }
            report.push_str(&details);
            let shown = if notes.is_empty() {
                String::new()
            } else {
                format!(" ({})", notes.join("; "))
            };
            summary
                .lines
                .push(format!("{}: {compiled}{shown}", target.thconfig));
            summary.failed += usize::from(failed);
            summary.warnings += usize::from(warned);
        }
        if checked == 0 {
            report.push_str("No Therion project is touched by this pull request.\n");
        }
        let _ = writeln!(
            report,
            "\n{} projects checked, {} failed, {} warnings.",
            checked, summary.failed, summary.warnings
        );
        summary.report = truncated(&report);
        summary.lines.push(format!(
            "{checked} projects checked, {} failed, {} warnings",
            summary.failed, summary.warnings
        ));
        if self.dry_run {
            summary.lines.push("dry run: nothing written".to_owned());
        } else {
            // A pull request that touches no project gets no comment, unless an older report
            // has to be corrected.
            // The result of the check does not depend on the comment: the exit code and the
            // lines of the terminal tell it even if the forge refuses the write.
            if let Err(error) =
                super::comment::upsert(self.forge, self.pr, MARKER, &summary.report, checked > 0)
            {
                eprintln!("warning: cannot write the report in the pull request: {error}");
            }
        }
        summary
    }

    /// The `.xvi` files that the compilation wrote and that the repository holds with other
    /// bytes (rule P-23).
    fn stale(&self, produced: &[super::Produced]) -> Vec<String> {
        produced
            .iter()
            .filter(|output| output.relative.to_ascii_lowercase().ends_with(".xvi"))
            .filter(|output| {
                let versioned = self.root.join(&output.relative);
                match (std::fs::read(&versioned), std::fs::read(&output.path)) {
                    (Ok(old), Ok(new)) => old != new,
                    // A file that the repository does not hold is no stale file.
                    (Err(_), _) => false,
                    // A file that cannot be read cannot be shown equal.
                    (Ok(_), Err(_)) => true,
                }
            })
            .map(|output| output.relative.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use thkit_testkit::TempTree;

    use super::{Check, MARKER, Summary};
    use crate::publish::engine::Options;
    use crate::publish::testing::{A, B, CAVITY, Fake, Forges, targets};

    /// A repository root that holds these versioned files.
    fn root(files: &[(&str, &str)]) -> TempTree {
        let files: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(path, content)| (*path, content.as_bytes()))
            .collect();
        TempTree::new("check", &files)
    }

    fn changed(paths: &[&str]) -> Options {
        Options {
            all: false,
            since: None,
            changed: paths.iter().map(|path| (*path).to_owned()).collect(),
            renames: Vec::new(),
        }
    }

    fn run(
        forge: &Forges,
        build: &mut Fake,
        root: &TempTree,
        options: &Options,
        dry_run: bool,
    ) -> Summary {
        let tracking = forge.tracking();
        Check {
            forge,
            build,
            root: root.root(),
            pr: 7,
            dry_run,
        }
        .run(
            &targets(),
            Some(&tracking),
            Some("0123456789abcdef"),
            options,
        )
    }

    fn rows() -> Forges {
        Forges::with_rows(&[
            (A, Some(CAVITY), false, "ok"),
            (B, None, true, "not published"),
        ])
    }

    #[test]
    fn a_project_that_compiles_with_a_fresh_xvi_passes() {
        let forge = rows();
        let root = root(&[("zone/A/plan.xvi", "content")]);
        let mut build = Fake::new();
        let summary = run(&forge, &mut build, &root, &changed(&[A]), false);
        assert_eq!(summary.failed, 0);
        assert_eq!(summary.warnings, 0);
        let report = forge.report().unwrap();
        assert!(report.starts_with(MARKER), "{report}");
        assert!(
            report.contains(&format!("link: cavity `{CAVITY}`")),
            "{report}"
        );
        assert!(report.contains("1 projects checked, 0 failed"), "{report}");
    }

    #[test]
    fn a_versioned_xvi_that_differs_fails_the_check() {
        let forge = rows();
        let root = root(&[("zone/A/plan.xvi", "an older drawing")]);
        let mut build = Fake::new();
        let summary = run(&forge, &mut build, &root, &changed(&[A]), false);
        assert_eq!(summary.failed, 1);
        assert!(
            forge
                .report()
                .unwrap()
                .contains("stale `.xvi`: `zone/A/plan.xvi`")
        );
    }

    #[test]
    fn a_new_xvi_is_not_stale() {
        let forge = rows();
        let root = root(&[]);
        let mut build = Fake::new();
        assert_eq!(
            run(&forge, &mut build, &root, &changed(&[A]), false).failed,
            0
        );
    }

    #[test]
    fn a_compilation_that_fails_fails_the_check_with_an_excerpt() {
        let forge = rows();
        let root = root(&[]);
        let mut build = Fake::new();
        build.failing.push(A);
        let summary = run(&forge, &mut build, &root, &changed(&[A, B]), false);
        assert_eq!(summary.failed, 1);
        // The other project is checked too.
        assert_eq!(build.compiled, [A, B]);
        let report = forge.report().unwrap();
        assert!(
            report.contains("compile fails: error: no such file"),
            "{report}"
        );
        assert!(report.contains("error: no such file"), "{report}");
    }

    #[test]
    fn a_model_without_a_coordinate_system_warns_and_passes() {
        let forge = rows();
        let root = root(&[]);
        let mut build = Fake::new();
        build.model = Fake::model_with(None);
        let summary = run(&forge, &mut build, &root, &changed(&[A]), false);
        assert_eq!(summary.failed, 0);
        assert_eq!(summary.warnings, 1);
        assert!(
            forge
                .report()
                .unwrap()
                .contains("warning: the relief will not apply")
        );
    }

    #[test]
    fn an_export_without_a_link_warns_and_passes() {
        let forge = Forges::with_rows(&[(A, None, false, "waiting")]);
        let root = root(&[]);
        let mut build = Fake::new();
        let summary = run(&forge, &mut build, &root, &changed(&[A, B]), false);
        assert_eq!(summary.failed, 0);
        // `B` has no row at all; `A` has a row without a cavity.
        assert_eq!(summary.warnings, 2);
        assert!(
            forge
                .report()
                .unwrap()
                .contains("warning: the project has an export and no link")
        );
    }

    #[test]
    fn a_pull_request_without_project_gets_no_comment_but_a_stale_report_is_fixed() {
        let forge = rows();
        let root = root(&[]);
        let mut build = Fake::new();
        run(&forge, &mut build, &root, &changed(&["README.md"]), false);
        assert_eq!(forge.comments.borrow().len(), 0);
        run(&forge, &mut build, &root, &changed(&[A]), false);
        run(&forge, &mut build, &root, &changed(&["README.md"]), false);
        let comments = forge.comments.borrow();
        assert_eq!(comments.len(), 1);
        assert!(comments[0].body.contains("No Therion project is touched"));
    }

    #[test]
    fn a_dry_run_writes_nothing() {
        let forge = rows();
        let root = root(&[]);
        let mut build = Fake::new();
        let summary = run(&forge, &mut build, &root, &changed(&[A]), true);
        assert_eq!(*forge.writes.borrow(), 0);
        assert!(summary.report.starts_with(MARKER));
    }
}
