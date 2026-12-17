//! The pass of `therion-update` (rules P-01 to P-20 of `docs/specs/spec-publication.md`).
//!
//! For each linked project that the commits touched, the pass compiles the project, deposits the
//! outputs in its folder, then deletes the outputs of the last pass. A failure stops the project,
//! never the pass. The commit published moves only when every project worked.

use std::fmt::Write as _;

use thkit_forge::tracking::{self, Link, Tracking};
use thkit_forge::{Forge, Language};
use thkit_ngkarst::Error as NgkError;
use thkit_visit::Counts;

use super::outputs::{self, Deposit, Discard, Plan, size_text};
use super::{Build, Store};
use crate::Error;
use crate::link::clues::plain;
use crate::link::reference;
use crate::short;

/// Marker of the report that the pass keeps on the tracking issue.
pub(crate) const MARKER: &str = "<!-- thkit:therion-update -->";

/// A project of the repository, as the pass sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    /// Path of the `thconfig`, relative to the root of the repository, with `/`.
    pub(crate) thconfig: String,
    /// The paths that the project reads, and the paths whose creation Therion would read instead.
    pub(crate) watched: Vec<String>,
    /// `true` if the project has an active `export`.
    pub(crate) exports: bool,
    /// The surveys and the scraps of its files, if the caller counted them.
    pub(crate) counts: Option<Counts>,
}

/// What the pass knows of the history.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Options {
    /// Publish every linked project (`--all`, or no commit published yet).
    pub(crate) all: bool,
    /// The last commit published, if there is one.
    pub(crate) since: Option<String>,
    /// The paths that changed since the last commit published.
    pub(crate) changed: Vec<String>,
    /// The `thconfig` renamed since the last commit: old path, new path.
    pub(crate) renames: Vec<(String, String)>,
}

/// What a pass did.
#[derive(Debug, Default)]
pub(crate) struct Summary {
    /// The report, one line per project.
    pub(crate) lines: Vec<String>,
    /// Projects that failed (rule P-18).
    pub(crate) failed: usize,
    /// Projects that the pass worked on.
    pub(crate) processed: usize,
    /// Linked projects that no commit touched.
    pub(crate) unchanged: usize,
    /// Projects without a cavity in the tracking issue.
    pub(crate) unlinked: usize,
    /// Projects that a human marked `Do not publish`.
    pub(crate) not_published: usize,
    /// `true` if the pass moved the commit published.
    pub(crate) advanced: bool,
}

impl Summary {
    /// The line of the counts: each project is in one of them (rule P-30).
    fn count(&mut self, dry_run: bool) {
        self.lines.push(format!(
            "{} projects {}, {} failed, {} unchanged, {} without a link, {} not published",
            self.processed - self.failed,
            if dry_run {
                "would be published"
            } else {
                "published"
            },
            self.failed,
            self.unchanged,
            self.unlinked,
            self.not_published
        ));
    }

    /// Reports a project that the pass does not work on (rule P-30).
    fn skip(&mut self, target: &Target, why: &str) {
        self.lines
            .push(format!("{}: skipped, {why}", target.thconfig));
    }

    /// Reports a project that has no cavity to publish on.
    fn skip_unlinked(&mut self, target: &Target, link: Option<&Link>) {
        match link {
            Some(link) if link.do_not_publish => {
                self.not_published += 1;
                self.skip(target, "not published");
            }
            Some(link) => {
                self.unlinked += 1;
                self.skip(target, &format!("no link ({})", link.last_run));
            }
            None => {
                self.unlinked += 1;
                self.skip(target, "no link (no row in the tracking issue)");
            }
        }
    }
}

/// The pass.
pub(crate) struct Engine<'a> {
    pub(crate) forge: &'a dyn Forge,
    pub(crate) store: &'a dyn Store,
    pub(crate) build: &'a mut dyn Build,
    /// The repository `owner/name`, for the references of the folders.
    pub(crate) repository: &'a str,
    /// Language of the tracking issue, if the run opens it.
    pub(crate) language: Language,
    /// Compile and report; write nothing (rule P-19).
    pub(crate) dry_run: bool,
}

/// The result of the work on a project.
struct Outcome {
    line: String,
    markdown: String,
    /// What the log says under the line, and the report of the issue does not (rule P-31).
    details: Vec<String>,
    failed: bool,
}

impl Outcome {
    /// A project that worked: the log and the issue say the same words (rule P-16).
    fn success(thconfig: &str, text: &str) -> Self {
        Self {
            line: format!("{thconfig}: {text}"),
            markdown: format!("- `{}`: {text}", code_safe(thconfig)),
            details: Vec::new(),
            failed: false,
        }
    }

    fn with(mut self, details: Vec<String>) -> Self {
        self.details = details;
        self
    }

    fn failure(thconfig: &str, what: &str, detail: &str) -> Self {
        let first = plain(&headline(detail)).trim().to_owned();
        let line = format!("{thconfig}: {what}: {first}");
        Self {
            markdown: format!(
                "- `{}`: {what}\n{}",
                code_safe(thconfig),
                fenced(&excerpt(detail))
            ),
            line,
            details: Vec::new(),
            failed: true,
        }
    }
}

/// The text of a report, cut at 60 000 characters with a note.
pub(crate) fn truncated(text: &str) -> String {
    if text.chars().count() <= 60_000 {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(59_900).collect();
    cut.push_str("\n\n(report cut: too long)\n");
    cut
}

/// A text in an inline code span.
pub(crate) fn code_safe(text: &str) -> String {
    text.replace(['`', '\n', '\r'], " ")
}

/// A short extract of a log (rule P-16): the first error of MetaPost with its context, if the log
/// holds one, then the lines that name an error, else the last lines. Each line has 200
/// characters at most.
pub(crate) fn excerpt(log: &str) -> String {
    let lines: Vec<&str> = log.lines().filter(|line| !line.trim().is_empty()).collect();
    let metapost = thkit_visit::metapost_errors(log);
    let header = metapost.as_ref().map(thkit_visit::MetaPostErrors::header);
    let block = metapost.map_or_else(Vec::new, |errors| errors.first);
    // The block and its header are in `lines` too: they do not count twice.
    let errors: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| line.to_ascii_lowercase().contains("error"))
        .filter(|line| header.as_deref() != Some(*line) && !block.iter().any(|b| b == line))
        .take(8)
        .collect();
    let chosen: Vec<&str> = if errors.is_empty() && block.is_empty() {
        lines[lines.len().saturating_sub(8)..].to_vec()
    } else {
        errors
    };
    let cut = |line: &str| line.chars().take(200).collect::<String>();
    header
        .iter()
        .map(String::as_str)
        .chain(block.iter().map(String::as_str))
        .chain(chosen.iter().copied())
        .map(cut)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The line that tells what failed: the line `! …` of the first error of MetaPost if the log
/// holds one, else the first line that names an error, else the last line.
pub(crate) fn headline(log: &str) -> String {
    thkit_visit::summary_line(log)
}

/// A block of code that its content cannot close, inside a list item: each line has the
/// indent of the item.
pub(crate) fn fenced(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut block = String::from("\n  ````\n");
    for line in text.replace('`', "'").lines() {
        block.push_str("  ");
        block.push_str(line);
        block.push('\n');
    }
    block.push_str("  ````\n");
    block
}

/// `true` if the project reads a file that changed (rule P-01).
pub(crate) fn touched(target: &Target, options: &Options) -> bool {
    options.all
        || target
            .watched
            .iter()
            .any(|path| options.changed.contains(path))
}

/// The start of the last commit published, for the report.
fn since(options: &Options) -> String {
    options
        .since
        .as_deref()
        .map_or_else(|| "the last pass".to_owned(), short)
}

/// Why the pass works on a project that [`touched`] selects (rule P-30).
fn reason(target: &Target, options: &Options) -> String {
    if options.all {
        return if options.since.is_some() {
            "every linked project is published (--all)".to_owned()
        } else {
            "no commit is published yet: every linked project is published".to_owned()
        };
    }
    let mut files: Vec<&String> = target
        .watched
        .iter()
        .filter(|path| options.changed.contains(path))
        .collect();
    files.sort();
    files.dedup();
    let shown: Vec<String> = files
        .iter()
        .take(3)
        .map(|path| format!("`{}`", code_safe(path)))
        .collect();
    let mut text = format!("changed since {}: {}", since(options), shown.join(", "));
    if files.len() > 3 {
        let _ = write!(text, " and {} more", files.len() - 3);
    }
    text
}

/// What the folder of a project holds, for a project that no commit touched.
enum Content {
    Empty,
    Filled,
    /// The pass cannot tell, for this reason: the project is skipped with a warning.
    Unknown(String),
}

/// Status codes by which ngkarst refuses one file, not the call (rule P-11): bad request, too
/// large, format refused, invalid.
fn refuses_the_file(error: &NgkError) -> bool {
    matches!(
        error,
        NgkError::Api {
            status: 400 | 413 | 415 | 422,
            ..
        }
    )
}

impl Engine<'_> {
    /// Runs the pass.
    ///
    /// # Errors
    ///
    /// [`Error`] if the tracking issue cannot be read or written. A failure on one project goes
    /// in the report (rule P-18).
    pub(crate) fn run(
        &mut self,
        targets: &[Target],
        head: Option<&str>,
        options: &Options,
    ) -> Result<Summary, Error> {
        let (issue, before) = tracking::read(self.forge)?.ok_or(Error::NoTrackingIssue)?;
        let mut summary = Summary::default();
        let mut markdown = Vec::new();
        for target in targets {
            let link = before
                .links
                .iter()
                .find(|link| link.thconfig == target.thconfig);
            let cavity = link
                .filter(|link| !link.do_not_publish)
                .and_then(|link| link.cavity.as_ref());
            let outcome = if let Some(cavity) = cavity {
                // A project that no commit touched is published anyway if its folder is empty: its
                // link is new (rule P-01).
                let reason = if touched(target, options) {
                    reason(target, options)
                } else {
                    match self.content(target, &cavity.uuid) {
                        Content::Empty => "new link, the folder is empty".to_owned(),
                        content => {
                            summary.unchanged += 1;
                            summary.skip(target, &format!("unchanged since {}", since(options)));
                            if let Content::Unknown(why) = content {
                                summary.lines.push(format!("  warning: {why}"));
                            }
                            continue;
                        }
                    }
                };
                let mut outcome = self.project(target, &cavity.uuid);
                outcome.details.insert(0, format!("reason: {reason}"));
                outcome
            } else if options.renames.iter().any(|(_, to)| *to == target.thconfig) {
                // A renamed project that no row follows yet waits for `link-update`: the commit
                // published stays where it is, else the project would never be published.
                Outcome::failure(
                    &target.thconfig,
                    "renamed project without a link",
                    "run thkit link-update, then thkit therion-update",
                )
            } else {
                summary.skip_unlinked(target, link);
                continue;
            };
            summary.processed += 1;
            summary.failed += usize::from(outcome.failed);
            summary.lines.push(outcome.line);
            let details = outcome.details.iter();
            summary
                .lines
                .extend(details.map(|detail| format!("  {detail}")));
            markdown.push(outcome.markdown);
        }
        summary.count(self.dry_run);
        if self.dry_run {
            summary.lines.push("dry run: nothing written".to_owned());
            return Ok(summary);
        }
        if summary.processed > 0 {
            let body = report(head, &markdown, summary.failed);
            // The report is a convenience: a failed write does not undo the publication.
            if let Err(error) =
                super::comment::upsert(self.forge, issue.number, MARKER, &body, true)
            {
                eprintln!("warning: cannot write the report on the tracking issue: {error}");
            }
        }
        self.move_commit(targets, &before, issue.number, head, &mut summary)?;
        Ok(summary)
    }

    /// Moves the last commit published to `head` if every project worked (rule P-17), and reports
    /// it.
    fn move_commit(
        &self,
        targets: &[Target],
        before: &Tracking,
        issue: u64,
        head: Option<&str>,
        summary: &mut Summary,
    ) -> Result<(), Error> {
        // The cells of the table keep their text: `link-update` compares them with the folders
        // (rule L-23).
        if summary.failed == 0 && head.is_some() {
            // Every row stays as it is, the rows of the projects that left Git included: `merge`
            // marks `absent` the rows that `found` lacks, and that is the work of `link-update`.
            let mut found: Vec<(String, String)> = before
                .links
                .iter()
                .map(|link| (link.thconfig.clone(), link.last_run.clone()))
                .collect();
            for target in targets {
                let known = found
                    .iter()
                    .any(|(thconfig, _)| *thconfig == target.thconfig);
                if !known && !target.thconfig.contains(['|', '`', '\n', '\r']) {
                    found.push((target.thconfig.clone(), "new".to_owned()));
                }
            }
            // `last_commit` is the commit of `link-update`: the two commands keep their own.
            let synced = tracking::sync_with(self.forge, &found, None, self.language, |tracking| {
                tracking.last_published = head.map(str::to_owned);
            });
            match synced {
                Ok((_, _, action)) => {
                    summary.advanced = action == tracking::SyncAction::Updated;
                }
                Err(error) => {
                    // The projects are published already: the report must not be lost.
                    for line in &summary.lines {
                        eprintln!("{line}");
                    }
                    return Err(error.into());
                }
            }
        }
        if let Some(head) = head {
            let fate = if summary.failed > 0 {
                format!("does not move: {} projects failed", summary.failed)
            } else if before.last_published.as_deref() == Some(head) {
                format!("stays at {}", short(head))
            } else {
                format!("moved to {}", short(head))
            };
            summary.lines.push(format!(
                "tracking issue #{issue}: last published commit {fate}"
            ));
        }
        Ok(())
    }

    /// What the folder of the project holds. A folder that is missing or misplaced is not created
    /// nor moved here: that is the work of `link-update` (rule P-03).
    fn content(&self, target: &Target, cavity: &str) -> Content {
        let unreadable = |error: NgkError| {
            let error = code_safe(&error.to_string());
            Content::Unknown(format!("cannot read the folder: {error}"))
        };
        let reference = reference(self.repository, &target.thconfig);
        let folders = match self.store.find_folders(&reference) {
            Ok(folders) => folders,
            Err(error) => return unreadable(error),
        };
        match folders.as_slice() {
            [] => Content::Unknown(
                "no folder for this project: run thkit link-update --all".to_owned(),
            ),
            [folder] if folder.cavity.as_deref() == Some(cavity) => {
                match self.store.folder_documents(cavity, &folder.uuid) {
                    Ok(documents) if documents.is_empty() => Content::Empty,
                    Ok(_) => Content::Filled,
                    Err(error) => unreadable(error),
                }
            }
            [_] => Content::Unknown(
                "the folder is on another cavity than the link: run thkit link-update --all"
                    .to_owned(),
            ),
            _ => Content::Unknown(
                "several folders for this project: delete the extra folders in ngkarst".to_owned(),
            ),
        }
    }

    /// The work on one project.
    fn project(&mut self, target: &Target, cavity: &str) -> Outcome {
        let thconfig = target.thconfig.as_str();
        let reference = reference(self.repository, thconfig);
        let folder = match self.store.find_folders(&reference) {
            Err(error) => {
                return Outcome::failure(thconfig, "cannot read the folders", &error.to_string());
            }
            Ok(folders) => match folders.as_slice() {
                [folder] => folder.clone(),
                [] => {
                    return Outcome::failure(
                        thconfig,
                        "no folder for this project",
                        "run thkit link-update",
                    );
                }
                _ => {
                    return Outcome::failure(
                        thconfig,
                        "several folders for this project",
                        "delete the extra folders in ngkarst",
                    );
                }
            },
        };
        if folder.cavity.as_deref() != Some(cavity) {
            return Outcome::failure(
                thconfig,
                "the folder is on another cavity than the link",
                "run thkit link-update",
            );
        }
        let mut context = vec![format!("folder {} on the cavity {cavity}", folder.uuid)];
        let start = std::time::Instant::now();
        let compiled = self.build.compile(thconfig);
        let seconds = start.elapsed().as_secs_f64();
        let built = match compiled {
            Ok(built) => built,
            Err(error) => {
                context.push(format!("the compilation failed after {seconds:.1} s"));
                return Outcome::failure(thconfig, "compile fails", &error).with(context);
            }
        };
        context.push(match target.counts {
            Some(counts) => format!(
                "compiled in {seconds:.1} s: {} surveys, {} scraps",
                counts.surveys, counts.scraps
            ),
            None => format!("compiled in {seconds:.1} s"),
        });
        let plan = outputs::inspect(thconfig, &built.outputs);
        let existing = match self.store.folder_documents(cavity, &folder.uuid) {
            Ok(documents) => documents,
            Err(error) => {
                return Outcome::failure(thconfig, "cannot read the folder", &error.to_string())
                    .with(context);
            }
        };
        let mut outcome = if self.dry_run {
            dry_report(thconfig, &plan, &built, existing.len())
        } else {
            self.deposit(thconfig, cavity, &folder.uuid, &built, &plan, &existing)
        };
        context.append(&mut outcome.details);
        outcome.with(context)
    }

    /// Deposits, then deletes (rule P-13).
    fn deposit(
        &self,
        thconfig: &str,
        cavity: &str,
        folder: &str,
        built: &super::Built,
        plan: &Plan,
        existing: &[thkit_ngkarst::Document],
    ) -> Outcome {
        let mut deposited = 0_usize;
        let mut details: Vec<String> = Vec::new();
        let mut discarded = discards(plan);
        let mut refusals: Vec<String> = plan.discard.iter().map(discard_detail).collect();
        for deposit in &plan.deposit {
            let produced = &built.outputs[deposit.index];
            let bytes = match std::fs::read(&produced.path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    return Outcome::failure(
                        thconfig,
                        "publish fails",
                        &format!("cannot read {}: {error}", deposit.name),
                    )
                    .with(details);
                }
            };
            match self
                .store
                .upload(cavity, folder, &deposit.name, &bytes, deposit.kind)
            {
                Ok(_) => {
                    // The log is no output of the project: it does not save a pass (rule P-13).
                    deposited += usize::from(!deposit.journal);
                    details.push(format!("deposited {}", deposit_text(deposit, produced)));
                }
                Err(error) if refuses_the_file(&error) => {
                    let name = code_safe(&deposit.name);
                    discarded.push(format!("`{name}` (refused by ngkarst{})", status(&error)));
                    let cause: String = code_safe(&error.to_string()).chars().take(200).collect();
                    refusals.push(format!("warning: `{name}` is not deposited: {cause}"));
                }
                // The old documents stay: the folder is never left empty (rule P-13).
                Err(error) => {
                    return Outcome::failure(
                        thconfig,
                        "publish fails",
                        &format!("{}: {error}", deposit.name),
                    )
                    .with(details);
                }
            }
        }
        details.extend(refusals);
        if deposited == 0 {
            return Outcome::failure(
                thconfig,
                "nothing to deposit",
                "the previous documents stay in the folder",
            )
            .with(details);
        }
        let mut deleted = 0_usize;
        let mut not_deleted = Vec::new();
        for document in existing {
            match self.store.delete_document(&document.uuid) {
                Ok(()) => deleted += 1,
                Err(error) => not_deleted.push(format!("{}: {error}", document.uuid)),
            }
        }
        if !not_deleted.is_empty() {
            return Outcome::failure(
                thconfig,
                "publish fails",
                &format!("cannot delete {}", not_deleted.join("; ")),
            )
            .with(details);
        }
        let text = facts(
            format!("published {deposited} documents, deleted {deleted} previous"),
            plan,
            &discarded,
        );
        Outcome::success(thconfig, &text).with(details)
    }
}

/// The HTTP status of a refusal, for the line of the project.
fn status(error: &NgkError) -> String {
    match error {
        NgkError::Api { status, .. } => format!(": HTTP {status}"),
        _ => String::new(),
    }
}

/// A file to deposit, with its type and its size.
fn deposit_text(deposit: &Deposit, produced: &super::Produced) -> String {
    format!(
        "`{}` ({}, {})",
        code_safe(&deposit.name),
        deposit.kind.code(),
        size_text(produced.size)
    )
}

/// The files that the plan discards, for the line of the project.
fn discards(plan: &Plan) -> Vec<String> {
    plan.discard
        .iter()
        .map(|discard| format!("`{}` ({})", code_safe(&discard.name), discard.reason))
        .collect()
}

/// The warning of a file that the plan discards.
fn discard_detail(discard: &Discard) -> String {
    format!(
        "warning: `{}` is not deposited: {}",
        code_safe(&discard.name),
        discard.reason
    )
}

/// The text of a project: what the pass did, then the warnings of the log, the relief and the
/// files discarded.
fn facts(mut text: String, plan: &Plan, discarded: &[String]) -> String {
    let _ = write!(text, ", {} warnings", plan.warnings);
    if plan.relief_missing {
        text.push_str(", relief not applicable");
    }
    if !discarded.is_empty() {
        let _ = write!(text, ", discarded: {}", discarded.join(", "));
    }
    text
}

/// What a pass would do for a project (rule P-19).
fn dry_report(thconfig: &str, plan: &Plan, built: &super::Built, existing: usize) -> Outcome {
    let documents = plan.deposit.iter().filter(|d| !d.journal).count();
    let text = facts(
        format!("would deposit {documents} documents, delete {existing} previous"),
        plan,
        &discards(plan),
    );
    let details = plan
        .deposit
        .iter()
        .map(|deposit| {
            let produced = &built.outputs[deposit.index];
            format!("would deposit {}", deposit_text(deposit, produced))
        })
        .chain(plan.discard.iter().map(discard_detail))
        .collect();
    Outcome::success(thconfig, &text).with(details)
}

/// The report on the tracking issue (rule P-16).
fn report(head: Option<&str>, projects: &[String], failed: usize) -> String {
    let commit = head.map_or_else(String::new, |head| {
        format!(" at `{}`", head.chars().take(8).collect::<String>())
    });
    let mut text = format!("{MARKER}\n### therion-update{commit}\n\n");
    if failed > 0 {
        let _ = write!(
            text,
            "{failed} projects failed: the commit published does not move.\n\n"
        );
    }
    for project in projects {
        text.push_str(project);
        if !project.ends_with('\n') {
            text.push('\n');
        }
    }
    truncated(&text)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use thkit_ngkarst::{Document, Error as NgkError, Folder, UploadKind};

    use super::{Engine, MARKER, Options};
    use crate::publish::Store;
    use crate::publish::testing::{A, B, CAVITY, FIRST, Fake, Forges, targets};

    const REPO: &str = "o/r";
    const OTHER: &str = "1c8d3b7f-3a4e-4d2c-8b9f-6e5a4d3c2b1a";
    const HEAD: &str = "9f3c2b1a05089e17f58bd5de8fa204407989558f";

    #[derive(Default)]
    struct Memory {
        folders: Vec<Folder>,
        documents: RefCell<Vec<Document>>,
        calls: RefCell<Vec<String>>,
        /// File name → status of the answer to its deposit.
        fail_deposit: HashMap<&'static str, u16>,
        /// Every deletion fails.
        fail_delete: bool,
    }

    impl Memory {
        fn with_folders(folders: &[(&str, &str)]) -> Self {
            Self {
                folders: folders
                    .iter()
                    .map(|(thconfig, cavity)| Folder {
                        uuid: format!("folder-{thconfig}"),
                        title: (*thconfig).to_owned(),
                        reference: Some(format!("{REPO}#{thconfig}")),
                        cavity: Some((*cavity).to_owned()),
                        locked: true,
                    })
                    .collect(),
                ..Self::default()
            }
        }

        fn holding(self, names: &[&str]) -> Self {
            *self.documents.borrow_mut() = names
                .iter()
                .map(|name| Document {
                    uuid: format!("old-{name}"),
                    title: (*name).to_owned(),
                })
                .collect();
            self
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl Store for Memory {
        fn find_folders(&self, reference: &str) -> Result<Vec<Folder>, NgkError> {
            Ok(self
                .folders
                .iter()
                .filter(|folder| folder.reference.as_deref() == Some(reference))
                .cloned()
                .collect())
        }
        fn folder_documents(&self, _: &str, _: &str) -> Result<Vec<Document>, NgkError> {
            Ok(self.documents.borrow().clone())
        }
        fn upload(
            &self,
            _: &str,
            _: &str,
            name: &str,
            _: &[u8],
            _: UploadKind,
        ) -> Result<Document, NgkError> {
            self.calls.borrow_mut().push(format!("upload {name}"));
            if let Some(status) = self.fail_deposit.get(name) {
                return Err(NgkError::Api {
                    status: *status,
                    code: None,
                    message: "no".to_owned(),
                });
            }
            let document = Document {
                uuid: format!("new-{}-{name}", self.calls.borrow().len()),
                title: name.to_owned(),
            };
            self.documents.borrow_mut().push(document.clone());
            Ok(document)
        }
        fn delete_document(&self, document: &str) -> Result<(), NgkError> {
            self.calls.borrow_mut().push(format!("delete {document}"));
            if self.fail_delete {
                return Err(NgkError::Transport("down".to_owned()));
            }
            self.documents
                .borrow_mut()
                .retain(|candidate| candidate.uuid != document);
            Ok(())
        }
    }

    fn run(
        forge: &Forges,
        store: &Memory,
        build: &mut Fake,
        options: &Options,
        dry_run: bool,
    ) -> Result<super::Summary, crate::Error> {
        Engine {
            forge,
            store,
            build,
            repository: REPO,
            language: thkit_forge::Language::default(),
            dry_run,
        }
        .run(&targets(), Some(HEAD), options)
    }

    fn changed(paths: &[&str]) -> Options {
        Options {
            all: false,
            since: Some(FIRST.to_owned()),
            changed: paths.iter().map(|path| (*path).to_owned()).collect(),
            renames: Vec::new(),
        }
    }

    fn two_rows() -> Forges {
        Forges::with_rows(&[
            (A, Some(CAVITY), false, &format!("ok {CAVITY}")),
            (B, Some(CAVITY), false, &format!("ok {CAVITY}")),
        ])
    }

    #[test]
    fn deposits_then_deletes_and_moves_the_commit() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, &format!("ok {CAVITY}"))]);
        let store = Memory::with_folders(&[(A, CAVITY)]).holding(&["old.pdf"]);
        let mut build = Fake::new();
        let summary = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        assert_eq!(summary.failed, 0);
        assert_eq!(
            store.calls(),
            [
                "upload A.3d",
                "upload plan.pdf",
                "upload cave.lox",
                "delete old-old.pdf"
            ]
        );
        let tracking = forge.tracking();
        assert_eq!(tracking.last_published.as_deref(), Some(HEAD));
        assert_eq!(tracking.links[0].last_run, format!("ok {CAVITY}"));
        assert!(forge.report().unwrap().starts_with(MARKER));
    }

    #[test]
    fn the_commit_of_link_update_stays_where_it_is() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let store = Memory::with_folders(&[(A, CAVITY)]);
        let mut build = Fake::new();
        run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        let tracking = forge.tracking();
        assert_eq!(tracking.last_commit.as_deref(), Some(FIRST));
        assert_eq!(tracking.last_published.as_deref(), Some(HEAD));
    }

    #[test]
    fn a_new_link_with_an_empty_folder_is_published_without_a_change() {
        let forge = two_rows();
        let store = Memory::with_folders(&[(A, CAVITY)]);
        let mut build = Fake::new();
        // `B` has no folder: the row is the work of `link-update`.
        let summary = run(&forge, &store, &mut build, &changed(&["README.md"]), false).unwrap();
        assert_eq!(build.compiled, [A]);
        assert_eq!(summary.failed, 0);
        // The folder now holds documents: the next pass leaves the project alone.
        let mut build = Fake::new();
        run(&forge, &store, &mut build, &changed(&["README.md"]), false).unwrap();
        assert_eq!(build.compiled.len(), 0);
    }

    #[test]
    fn a_second_pass_without_change_writes_nothing() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, &format!("ok {CAVITY}"))]);
        let store = Memory::with_folders(&[(A, CAVITY)]);
        let mut build = Fake::new();
        run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        let writes = *forge.writes.borrow();
        let calls = store.calls().len();
        let summary = run(&forge, &store, &mut build, &changed(&[]), false).unwrap();
        assert_eq!(summary.processed, 0);
        assert_eq!(*forge.writes.borrow(), writes);
        assert_eq!(store.calls().len(), calls);
    }

    #[test]
    fn only_the_touched_linked_projects_are_compiled() {
        let forge = Forges::with_rows(&[
            (A, Some(CAVITY), false, "ok"),
            (B, Some(CAVITY), true, "not published"),
            ("zone/C/thconfig", None, false, "waiting"),
        ]);
        let store = Memory::with_folders(&[(A, CAVITY), (B, CAVITY)]);
        let mut build = Fake::new();
        // A file that the project reads, not its `thconfig`, changed.
        run(
            &forge,
            &store,
            &mut build,
            &changed(&["zone/A/data.th", "zone/B/data.th"]),
            false,
        )
        .unwrap();
        assert_eq!(build.compiled, [A]);
        // Every linked project, with `--all`.
        let mut build = Fake::new();
        let all = Options {
            all: true,
            since: Some(FIRST.to_owned()),
            changed: Vec::new(),
            renames: Vec::new(),
        };
        run(&forge, &store, &mut build, &all, false).unwrap();
        assert_eq!(build.compiled, [A]);
    }

    #[test]
    fn a_compilation_that_fails_keeps_the_folder_and_the_commit() {
        let forge = two_rows();
        let store = Memory::with_folders(&[(A, CAVITY), (B, CAVITY)]).holding(&["old.pdf"]);
        let mut build = Fake::new();
        build.failing.push(A);
        let summary = run(&forge, &store, &mut build, &changed(&[A, B]), false).unwrap();
        assert_eq!(summary.failed, 1);
        // The other project is published; the failed one leaves its folder alone.
        assert_eq!(build.compiled, [A, B]);
        let deletes = store
            .calls()
            .iter()
            .filter(|call| call.starts_with("delete"))
            .count();
        assert_eq!(deletes, 1);
        assert_eq!(forge.tracking().last_published.as_deref(), None);
        let report = forge.report().unwrap();
        assert!(report.contains("compile fails"), "{report}");
        assert!(report.contains("error: no such file"), "{report}");
        assert!(
            report.contains("the commit published does not move"),
            "{report}"
        );
    }

    #[test]
    fn a_failed_deposit_deletes_nothing() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let mut store = Memory::with_folders(&[(A, CAVITY)]).holding(&["old.pdf"]);
        store.fail_deposit.insert("cave.lox", 503);
        let mut build = Fake::new();
        let summary = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        assert_eq!(summary.failed, 1);
        assert!(store.calls().iter().all(|call| !call.starts_with("delete")));
        assert_eq!(forge.tracking().last_published.as_deref(), None);
    }

    #[test]
    fn an_interrupted_pass_is_played_again_without_duplicates() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let mut store = Memory::with_folders(&[(A, CAVITY)]).holding(&["old.pdf"]);
        store.fail_deposit.insert("cave.lox", 503);
        let mut build = Fake::new();
        let first = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        assert_eq!(first.failed, 1);
        // The folder holds the old document and the two that the first pass deposited: the model
        // leads, then `plan.pdf`; `cave.lox` fails.
        assert_eq!(store.documents.borrow().len(), 3);
        // ngkarst is back: the commit did not move, so the next pass publishes the project again.
        store.fail_deposit.clear();
        let options = Options {
            all: true,
            since: Some(FIRST.to_owned()),
            changed: Vec::new(),
            renames: Vec::new(),
        };
        let second = run(&forge, &store, &mut build, &options, false).unwrap();
        assert_eq!(second.failed, 0);
        let mut titles: Vec<String> = store
            .documents
            .borrow()
            .iter()
            .map(|document| document.title.clone())
            .collect();
        titles.sort();
        assert_eq!(titles, ["A.3d", "cave.lox", "plan.pdf"]);
        assert_eq!(forge.tracking().last_published.as_deref(), Some(HEAD));
    }

    #[test]
    fn an_output_that_ngkarst_refuses_is_discarded_and_cited() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let mut store = Memory::with_folders(&[(A, CAVITY)]).holding(&["old.pdf"]);
        store.fail_deposit.insert("cave.lox", 415);
        let mut build = Fake::new();
        let summary = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        assert_eq!(summary.failed, 0);
        assert!(store.calls().contains(&"delete old-old.pdf".to_owned()));
        assert!(
            forge
                .report()
                .unwrap()
                .contains("discarded: `cave.lox` (refused by ngkarst: HTTP 415)")
        );
        // The log gives the answer of ngkarst.
        assert!(
            summary.lines.contains(
                &"  warning: `cave.lox` is not deposited: ngkarst answered 415: no".to_owned()
            ),
            "{:?}",
            summary.lines
        );
        assert_eq!(forge.tracking().last_published.as_deref(), Some(HEAD));
    }

    #[test]
    fn the_log_lists_the_deposits_and_the_issue_keeps_the_same_line() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let store = Memory::with_folders(&[(A, CAVITY)]);
        let mut build = Fake::new();
        build.extra.push("cave-list.html");
        let summary = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        let text = "published 3 documents, deleted 0 previous, 0 warnings, discarded: \
                    `cave-list.html` (HTML file, not sent: ngkarst refuses it)";
        assert_eq!(summary.lines[0], format!("{A}: {text}"));
        let report = forge.report().unwrap();
        assert!(report.contains(&format!("- `{A}`: {text}\n")), "{report}");
        for detail in [
            "  deposited `plan.pdf` (topographie, 1 KB)",
            "  deposited `A.3d` (topo_logiciel, 1 KB)",
            "  warning: `cave-list.html` is not deposited: HTML file, not sent: ngkarst refuses it",
        ] {
            assert!(
                summary.lines.iter().any(|line| line == detail),
                "{detail}\n{:?}",
                summary.lines
            );
            assert!(!report.contains(detail.trim()), "{report}");
        }
        // The file was never sent.
        assert!(!store.calls().iter().any(|call| call.contains("html")));
    }

    #[test]
    fn a_deposit_that_fails_lists_what_is_deposited_already() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let mut store = Memory::with_folders(&[(A, CAVITY)]);
        store.fail_deposit.insert("cave.lox", 503);
        let summary = run(&forge, &store, &mut Fake::new(), &changed(&[A]), false).unwrap();
        assert!(summary.lines[0].contains("publish fails"));
        let deposited = |line: &&String| line.starts_with("  deposited");
        assert_eq!(summary.lines.iter().filter(deposited).count(), 2);
    }

    #[test]
    fn the_log_with_warnings_is_deposited_and_counted() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let store = Memory::with_folders(&[(A, CAVITY)]);
        let mut build = Fake::new();
        build.log = Some("therion: warning -- one\nfine\nWARNING two\n");
        let summary = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        assert_eq!(summary.failed, 0);
        // The log goes last, after the outputs.
        assert_eq!(store.calls().last().unwrap(), "upload therion.log");
        let report = forge.report().unwrap();
        assert!(
            report.contains("published 3 documents, deleted 0 previous, 2 warnings"),
            "{report}"
        );
    }

    #[test]
    fn a_log_without_warning_is_not_deposited() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let store = Memory::with_folders(&[(A, CAVITY)]);
        let mut build = Fake::new();
        build.log = Some("all fine\n");
        run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        assert!(!store.calls().contains(&"upload therion.log".to_owned()));
        let report = forge.report().unwrap();
        assert!(report.contains("0 warnings"), "{report}");
    }

    #[test]
    fn the_log_does_not_save_a_pass_without_another_deposit() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let mut store = Memory::with_folders(&[(A, CAVITY)]).holding(&["old.pdf"]);
        for name in ["plan.pdf", "cave.lox", "A.3d"] {
            store.fail_deposit.insert(name, 415);
        }
        let mut build = Fake::new();
        build.log = Some("warning\n");
        let summary = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        assert_eq!(summary.failed, 1);
        assert!(
            summary.lines[0].contains("nothing to deposit"),
            "{:?}",
            summary.lines
        );
        // The old document stays, and nothing is deleted.
        assert!(!store.calls().iter().any(|call| call.starts_with("delete")));
        assert_eq!(forge.tracking().last_published, None);
    }

    #[test]
    fn a_model_without_a_coordinate_system_says_that_the_relief_is_not_applicable() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let store = Memory::with_folders(&[(A, CAVITY)]);
        let mut build = Fake::new();
        build.model = Fake::model_with(None);
        let summary = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        // The model is deposited, and the pass is not an error.
        assert_eq!(summary.failed, 0);
        assert!(store.calls().contains(&"upload A.3d".to_owned()));
        assert!(summary.lines[0].contains("relief not applicable"));
        let report = forge.report().unwrap();
        assert!(report.contains("relief not applicable"), "{report}");
        // With a coordinate system, nothing is said.
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let mut build = Fake::new();
        run(
            &forge,
            &Memory::with_folders(&[(A, CAVITY)]),
            &mut build,
            &changed(&[A]),
            false,
        )
        .unwrap();
        assert!(!forge.report().unwrap().contains("relief"));
    }

    #[test]
    fn a_folder_on_another_cavity_or_missing_is_an_error_of_the_project() {
        let forge = two_rows();
        let store = Memory::with_folders(&[(A, OTHER)]);
        let mut build = Fake::new();
        let summary = run(&forge, &store, &mut build, &changed(&[A, B]), false).unwrap();
        assert_eq!(summary.failed, 2);
        assert_eq!(build.compiled.len(), 0);
        assert_eq!(store.calls().len(), 0);
        let report = forge.report().unwrap();
        assert!(report.contains("another cavity"), "{report}");
        assert!(report.contains("no folder"), "{report}");
    }

    #[test]
    fn a_dry_run_compiles_and_writes_nothing() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let store = Memory::with_folders(&[(A, CAVITY)]).holding(&["old.pdf"]);
        let mut build = Fake::new();
        let summary = run(&forge, &store, &mut build, &changed(&[A]), true).unwrap();
        assert_eq!(build.compiled, [A]);
        assert_eq!(store.calls().len(), 0);
        assert_eq!(*forge.writes.borrow(), 0);
        assert!(
            summary.lines[0].contains("would deposit 3"),
            "{:?}",
            summary.lines
        );
        assert!(summary.lines[0].contains("delete 1"), "{:?}", summary.lines);
        assert!(
            summary.lines[0].contains("0 warnings"),
            "{:?}",
            summary.lines
        );
    }

    #[test]
    fn the_commit_moves_when_no_project_is_touched() {
        let forge = two_rows();
        let store = Memory::with_folders(&[(A, CAVITY), (B, CAVITY)]).holding(&["old.pdf"]);
        let mut build = Fake::new();
        let summary = run(&forge, &store, &mut build, &changed(&["README.md"]), false).unwrap();
        assert_eq!(summary.processed, 0);
        assert!(summary.advanced);
        assert!(forge.report().is_none());
        assert_eq!(forge.tracking().last_published.as_deref(), Some(HEAD));
    }

    #[test]
    fn without_a_tracking_issue_the_pass_stops() {
        let forge = Forges::default();
        let store = Memory::default();
        let mut build = Fake::new();
        let error = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap_err();
        assert!(matches!(error, crate::Error::NoTrackingIssue));
    }

    #[test]
    fn the_report_comment_is_rewritten_not_repeated() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let store = Memory::with_folders(&[(A, CAVITY)]);
        let mut build = Fake::new();
        run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        assert_eq!(forge.comments.borrow().len(), 1);
    }

    #[test]
    fn the_headline_names_the_cause_and_the_block_stays_in_its_list_item() {
        let log = "Therion fails on the project copy:\nreading\ntherion: error -- no file\nend";
        assert_eq!(super::headline(log), "therion: error -- no file");
        assert_eq!(super::headline("a\nb\n"), "b");
        let block = super::fenced("one\ntwo ``` three");
        assert_eq!(block, "\n  ````\n  one\n  two ''' three\n  ````\n");
    }

    #[test]
    fn the_first_error_of_metapost_leads_the_excerpt_and_the_headline() {
        let log = "Therion fails on the after copy:\n6 MetaPost errors, the first one:\n\
            ! Unknown relation will be considered false.\n<to be read again> \n   :\n\
            l.7014 ...n,(0.0))(\"\")\n\n(./mptextmp.mp) [16] )\n\
            therion: error -- metapost exit code -- 512";
        assert_eq!(
            super::headline(log),
            "! Unknown relation will be considered false."
        );
        let excerpt = super::excerpt(log);
        let lines: Vec<&str> = excerpt.lines().collect();
        assert_eq!(lines[0], "6 MetaPost errors, the first one:");
        assert_eq!(lines[1], "! Unknown relation will be considered false.");
        assert_eq!(lines[4], "l.7014 ...n,(0.0))(\"\")");
        assert_eq!(lines[5], "therion: error -- metapost exit code -- 512");
        assert_eq!(lines.len(), 6, "{excerpt}");
    }

    #[test]
    fn a_metapost_block_cannot_leave_its_code_block() {
        // The log of a project is not trusted: it tries to close the fence and to write Markdown.
        let log = "! ````\n```` \n@admin [x](https://evil.example)\n\nend";
        let report = super::fenced(&super::excerpt(log));
        assert_eq!(report.matches("````").count(), 2, "{report}");
        assert!(
            report
                .lines()
                .all(|line| line.is_empty() || line.starts_with("  ")),
            "{report}"
        );
    }

    #[test]
    fn a_pass_where_every_output_is_discarded_fails_and_keeps_the_folder() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let mut store = Memory::with_folders(&[(A, CAVITY)]).holding(&["old.pdf"]);
        for name in ["plan.pdf", "cave.lox", "A.3d"] {
            store.fail_deposit.insert(name, 415);
        }
        let mut build = Fake::new();
        let summary = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        assert_eq!(summary.failed, 1);
        assert!(
            summary.lines[0].contains("nothing to deposit"),
            "{:?}",
            summary.lines
        );
        assert_eq!(store.documents.borrow().len(), 1);
        assert_eq!(forge.tracking().last_published, None);
    }

    #[test]
    fn a_deletion_that_fails_fails_the_project() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let mut store = Memory::with_folders(&[(A, CAVITY)]).holding(&["old.pdf"]);
        store.fail_delete = true;
        let mut build = Fake::new();
        let summary = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        assert_eq!(summary.failed, 1);
        assert!(
            summary.lines[0].contains("cannot delete"),
            "{:?}",
            summary.lines
        );
        assert_eq!(forge.tracking().last_published, None);
    }

    #[test]
    fn the_rows_of_projects_that_left_git_keep_their_state() {
        // `zone/Z/thconfig` is no project any more: only `link-update` marks or deletes it.
        let forge = Forges::with_rows(&[
            (A, Some(CAVITY), false, "ok"),
            (
                "zone/Z/thconfig",
                Some(CAVITY),
                false,
                "error: delete failed",
            ),
        ]);
        let store = Memory::with_folders(&[(A, CAVITY)]);
        let mut build = Fake::new();
        run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        let tracking = forge.tracking();
        let row = tracking
            .links
            .iter()
            .find(|link| link.thconfig == "zone/Z/thconfig")
            .unwrap();
        assert_eq!(row.last_run, "error: delete failed");
        assert_eq!(tracking.last_published.as_deref(), Some(HEAD));
    }

    #[test]
    fn a_renamed_project_that_no_row_follows_yet_holds_the_commit_back() {
        // `link-update` did not move the row of `zone/A/thconfig` to its new path yet.
        let forge = Forges::with_rows(&[(B, Some(CAVITY), false, "ok")]);
        let store = Memory::with_folders(&[(B, CAVITY)]);
        let mut build = Fake::new();
        let options = Options {
            all: false,
            since: Some(FIRST.to_owned()),
            changed: vec![A.to_owned()],
            renames: vec![("zone/old/thconfig".to_owned(), A.to_owned())],
        };
        let summary = run(&forge, &store, &mut build, &options, false).unwrap();
        assert_eq!(summary.failed, 1);
        assert!(summary.lines[0].contains("renamed project without a link"));
        assert_eq!(forge.tracking().last_published, None);
        // An ordinary project without a link is no failure.
        let options = changed(&[A]);
        let summary = run(&forge, &store, &mut build, &options, false).unwrap();
        assert_eq!(summary.failed, 0);
    }

    #[test]
    fn a_report_that_is_too_long_says_it_was_cut() {
        let long = "x".repeat(70_000);
        let cut = super::truncated(&long);
        assert!(cut.ends_with("(report cut: too long)\n"));
        assert!(cut.chars().count() < 60_100);
        assert_eq!(super::truncated("short"), "short");
    }

    #[test]
    fn each_project_says_why_it_is_published_or_skipped() {
        let mut projects = targets();
        for name in ["C", "D", "E"] {
            let mut target = projects[1].clone();
            target.thconfig = format!("zone/{name}/thconfig");
            target.watched = vec![target.thconfig.clone()];
            projects.push(target);
        }
        projects[0].watched = ["1.th", "2.th", "3.th", "4.th", "5.th"]
            .map(str::to_owned)
            .to_vec();
        projects[0].counts = Some(thkit_visit::Counts {
            surveys: 3,
            scraps: 12,
        });
        let forge = Forges::with_rows(&[
            (A, Some(CAVITY), false, "ok"),
            (B, Some(CAVITY), false, "ok"),
            ("zone/C/thconfig", None, false, "no candidate"),
            ("zone/D/thconfig", Some(CAVITY), true, "not published"),
        ]);
        // `B` has no folder: the old code hid it.
        let store = Memory::with_folders(&[(A, CAVITY)]);
        let options = changed(&["5.th", "4.th", "3.th", "2.th", "1.th"]);
        let mut build = Fake::new();
        let summary = Engine {
            forge: &forge,
            store: &store,
            build: &mut build,
            repository: REPO,
            language: thkit_forge::Language::default(),
            dry_run: false,
        }
        .run(&projects, Some(HEAD), &options)
        .unwrap();
        let report = summary.lines.join("\n");
        for line in [
            "  reason: changed since 05089e17: `1.th`, `2.th`, `3.th` and 2 more".to_owned(),
            format!("  folder folder-{A} on the cavity {CAVITY}"),
            format!("{B}: skipped, unchanged since 05089e17"),
            "  warning: no folder for this project: run thkit link-update --all".to_owned(),
            "zone/C/thconfig: skipped, no link (no candidate)".to_owned(),
            "zone/D/thconfig: skipped, not published".to_owned(),
            "zone/E/thconfig: skipped, no link (no row in the tracking issue)".to_owned(),
            "1 projects published, 0 failed, 1 unchanged, 2 without a link, 1 not published"
                .to_owned(),
            "tracking issue #7: last published commit moved to 9f3c2b1a".to_owned(),
        ] {
            assert!(summary.lines.contains(&line), "{line}\n{report}");
        }
        assert!(report.contains(" s: 3 surveys, 12 scraps"), "{report}");
    }

    #[test]
    fn the_reason_tells_all_from_a_first_publication_and_from_a_new_link() {
        let run_with = |options: &Options| {
            let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
            let store = Memory::with_folders(&[(A, CAVITY)]);
            run(&forge, &store, &mut Fake::new(), options, false)
                .unwrap()
                .lines[1]
                .clone()
        };
        let mut options = Options {
            all: true,
            since: Some(FIRST.to_owned()),
            ..Options::default()
        };
        assert!(run_with(&options).contains("(--all)"));
        options.since = None;
        assert!(run_with(&options).contains("no commit is published yet"));
        assert!(run_with(&changed(&[])).contains("reason: new link, the folder is empty"));
    }

    #[test]
    fn a_failure_says_that_the_commit_does_not_move() {
        let forge = Forges::with_rows(&[(A, Some(CAVITY), false, "ok")]);
        let store = Memory::with_folders(&[(A, CAVITY)]);
        let mut build = Fake::new();
        build.failing.push(A);
        let summary = run(&forge, &store, &mut build, &changed(&[A]), false).unwrap();
        assert_eq!(
            summary.lines.last().unwrap(),
            "tracking issue #7: last published commit does not move: 1 projects failed"
        );
        assert!(
            summary
                .lines
                .iter()
                .any(|line| line.starts_with("  the compilation failed after"))
        );
    }
}
