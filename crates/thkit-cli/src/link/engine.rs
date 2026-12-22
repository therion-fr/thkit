//! The passes of `link-init` and `link-update` (rules L-10 to L-27 of
//! `docs/specs/spec-liens.md`).
//!
//! The pass reads the tracking issue and ngkarst, decides what each project needs, does it in
//! ngkarst, then writes the issue once. The issue is the source of truth: a failed write in
//! ngkarst leaves a row that the next `link-update` brings back in line.

use std::fmt::Write as _;

use thkit_forge::tracking::{self, ABSENT, CavityRef, Proposal, SyncAction, Tracking};
use thkit_forge::{Forge, Language};
use thkit_ngkarst::{Cavity, Entrance, Error as NgkError, Folder};

use super::clues::{
    Candidate, Decision, Declared, Facts, MAX_DISTANCE_METRES, candidates, decide, declared, plain,
    with_declared,
};
use super::{EntranceSource, MAX_REFERENCE, Ngkarst, NoEntrances, ProjectInfo, reference, title};
use crate::Error;
use crate::publish::engine::code_safe;

/// The command that runs the pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mode {
    /// `link-init`: decide for the projects without a link (rule L-10). It holds the renames of
    /// Git since the last commit processed: their targets are left to `link-update` (rule L-24).
    Init(Vec<(String, String)>),
    /// `link-update`: bring ngkarst in line with the issue (rule L-21).
    Update(UpdateOptions),
}

/// What `link-update` knows of the history of Git.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct UpdateOptions {
    /// Check every row, not only the rows that changed (`--all`).
    pub(crate) all: bool,
    /// The `thconfig` renamed or moved since the last commit processed: old path, new path.
    pub(crate) renames: Vec<(String, String)>,
    /// The paths of the `thconfig` that changed since the last commit processed.
    pub(crate) changed: Vec<String>,
    /// No commit was processed yet: a renamed `thconfig` cannot be told from a deleted one.
    pub(crate) no_history: bool,
}

/// How a project ends a pass. Each project has one kind, so the counts of the report add up to the
/// number of projects (rule L-30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The folder is in line with the link.
    Linked,
    /// A human ticked `Do not publish`.
    NotPublished,
    /// Proposals wait for a human, or `link-init` did not decide the row yet.
    Waiting,
    NoCandidate,
    NoExport,
    /// Therion failed at the last decision: the row cannot be linked without a human.
    TherionFails,
    /// A human or Git changed the row, and only `link-update` may apply that change.
    Left,
    Error,
}

/// The number of projects of each [`Kind`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Tally {
    pub(crate) linked: usize,
    pub(crate) not_published: usize,
    pub(crate) waiting: usize,
    pub(crate) no_candidate: usize,
    pub(crate) no_export: usize,
    pub(crate) therion_fails: usize,
    pub(crate) left: usize,
    pub(crate) in_error: usize,
}

impl Tally {
    fn add(&mut self, kind: Kind) {
        let count = match kind {
            Kind::Linked => &mut self.linked,
            Kind::NotPublished => &mut self.not_published,
            Kind::Waiting => &mut self.waiting,
            Kind::NoCandidate => &mut self.no_candidate,
            Kind::NoExport => &mut self.no_export,
            Kind::TherionFails => &mut self.therion_fails,
            Kind::Left => &mut self.left,
            Kind::Error => &mut self.in_error,
        };
        *count += 1;
    }

    /// The last line of the report. `errors` counts every error of the pass: an error of a row
    /// whose project left Git is no error of a project.
    fn line(&self, projects: usize, errors: usize) -> String {
        let mut line = format!(
            "{projects} projects: {} linked, {} not published, {} waiting for a human, \
             {} no candidate, {} no export, {} Therion fails, {} in error",
            self.linked,
            self.not_published,
            self.waiting,
            self.no_candidate,
            self.no_export,
            self.therion_fails,
            self.in_error
        );
        if self.left > 0 {
            let _ = write!(line, ", {} left to link-update", self.left);
        }
        let others = errors.saturating_sub(self.in_error);
        if others > 0 {
            let _ = write!(line, "; {others} rows without a project in error");
        }
        line
    }
}

/// What a pass did.
#[derive(Debug, Default)]
pub(crate) struct Summary {
    /// The report, one line per fact.
    pub(crate) lines: Vec<String>,
    /// Rows that ended in an error (rule L-26).
    pub(crate) errors: usize,
    /// The projects, by the state that the pass leaves them in.
    pub(crate) tally: Tally,
    /// What the write of the issue did; `None` for a dry run.
    pub(crate) issue: Option<SyncAction>,
}

/// The pass.
pub(crate) struct Engine<'a> {
    /// The forge that holds the tracking issue.
    pub(crate) forge: &'a dyn Forge,
    /// ngkarst.
    pub(crate) ngkarst: &'a dyn Ngkarst,
    /// Where the entrances of a project come from.
    pub(crate) entrances: &'a mut dyn EntranceSource,
    /// The repository `owner/name`, for the references of the folders.
    pub(crate) repository: &'a str,
    /// Language of the tracking issue, if the pass opens it.
    pub(crate) language: Language,
    /// Write nothing (rule L-14).
    pub(crate) dry_run: bool,
    /// `true` if a path still exists in the repository: a `thconfig` that is no project any more
    /// keeps its folder (rule L-22).
    pub(crate) exists: &'a dyn Fn(&str) -> bool,
}

/// The state of a row between the rename of its `thconfig` and the work on its folder: it is never
/// written in the issue.
const RENAMED: &str = "renamed";

/// The `thconfig` that Git renamed: old path, new path.
type Renames<'a> = &'a [(String, String)];

/// A change of the issue, made after the merge of the projects.
#[derive(Debug)]
enum Edit {
    SetState {
        thconfig: String,
        state: String,
    },
    SetCavity {
        thconfig: String,
        uuid: String,
    },
    SetProposals {
        thconfig: String,
        texts: Vec<String>,
    },
    MoveRow {
        from: String,
        to: String,
    },
}

/// What the pass knows of a row.
#[derive(Debug, Clone)]
struct Row {
    cavity: Option<String>,
    do_not_publish: bool,
    last_run: String,
    proposals: usize,
}

/// The result of the work on a row.
struct Outcome {
    state: String,
    kind: Kind,
    /// The pass has to count and report the error.
    failed: bool,
}

impl Outcome {
    fn ok(kind: Kind, state: impl Into<String>) -> Self {
        Self {
            state: state.into(),
            kind,
            failed: false,
        }
    }

    /// A failure that the pass counted and reported already: the state goes in the row as it is.
    fn counted(state: String) -> Self {
        Self::ok(Kind::Error, state)
    }

    fn error(error: &dyn std::fmt::Display) -> Self {
        let text = plain(&error.to_string());
        Self {
            state: format!("error: {}", text.chars().take(150).collect::<String>()),
            kind: Kind::Error,
            failed: true,
        }
    }
}

/// Everything that a pass collects before it writes.
#[derive(Default)]
struct Pass {
    found: Vec<(String, String)>,
    edits: Vec<Edit>,
    summary: Summary,
    ngkarst_entrances: Option<Vec<Entrance>>,
}

impl Pass {
    /// Reports a project that the pass leaves as it is.
    fn leave(&mut self, kind: Kind, thconfig: &str, proposals: usize) {
        self.summary
            .lines
            .push(format!("{thconfig}: {}", waiting_line(kind, proposals)));
    }
}

/// Reports the projects whose path the issue cannot hold (rule S-33).
fn refuse(pass: &mut Pass, refused: &[&ProjectInfo]) {
    for project in refused {
        pass.summary.errors += 1;
        pass.summary.tally.add(Kind::Error);
        pass.summary.lines.push(format!(
            "{}: error: the path holds `|`, a backtick or a line break",
            project.thconfig.escape_debug()
        ));
    }
}

/// The kind of a row that a human or an earlier pass settled.
fn settled_kind(row: &Row) -> Kind {
    if row.do_not_publish {
        Kind::NotPublished
    } else {
        Kind::Linked
    }
}

/// The state that a row in line with ngkarst carries (rule L-23): a human who changes the
/// cavity or the box makes it differ.
fn applied_marker(row: &Row) -> Option<String> {
    if row.do_not_publish {
        Some("not published".to_owned())
    } else {
        row.cavity.as_ref().map(|uuid| format!("ok {uuid}"))
    }
}

/// A cavity for the report: its name, if ngkarst knows it, and its uuid.
fn cavity_text(cavities: &[Cavity], uuid: &str) -> String {
    match cavities.iter().find(|cavity| cavity.uuid == uuid) {
        Some(cavity) => format!("{} ({uuid})", code_safe(&cavity.name)),
        None => uuid.to_owned(),
    }
}

/// A folder for the report: its title, its uuid and its cavity.
fn folder_text(cavities: &[Cavity], folder: &Folder) -> String {
    let place = folder.cavity.as_deref().map_or_else(
        || "outside a cavity".to_owned(),
        |uuid| format!("on the cavity {}", cavity_text(cavities, uuid)),
    );
    format!("`{}` ({}) {place}", code_safe(&folder.title), folder.uuid)
}

/// `true` if ngkarst gives the position of this entrance, and the entrance is on this cavity.
fn is_placed_on(entrance: &Entrance, cavity: &str) -> bool {
    entrance.position.is_some()
        && entrance
            .cavity
            .as_ref()
            .is_some_and(|known| known.uuid == cavity)
}

/// Why a row without a link has none, for a row that the pass leaves as it is.
fn waiting_kind(row: &Row, project: &ProjectInfo) -> Kind {
    match row.last_run.as_str() {
        _ if project.exports.is_empty() => Kind::NoExport,
        "no export" => Kind::NoExport,
        "no candidate" => Kind::NoCandidate,
        "therion fails" => Kind::TherionFails,
        _ => Kind::Waiting,
    }
}

/// The line of a project without a link that the pass leaves as it is.
fn waiting_line(kind: Kind, proposals: usize) -> String {
    let count = format!("{proposals} proposals in the tracking issue");
    match kind {
        Kind::NoExport => "no export".to_owned(),
        Kind::NoCandidate => "no candidate".to_owned(),
        Kind::TherionFails if proposals == 0 => "Therion failed at the last decision".to_owned(),
        Kind::TherionFails => format!("Therion failed at the last decision, {count}"),
        Kind::Left => "left to link-update".to_owned(),
        _ if proposals == 0 => "waiting for a decision of link-init".to_owned(),
        _ => format!("waiting for a human, {count}"),
    }
}

impl Engine<'_> {
    /// Runs the pass.
    ///
    /// # Errors
    ///
    /// [`Error`] if the issue, the list of cavities or the write of the issue fails. A failure on
    /// one row is not an error of the pass: it goes in the row (rule L-26).
    pub(crate) fn run(
        &mut self,
        projects: &[ProjectInfo],
        head: Option<&str>,
        mode: &Mode,
    ) -> Result<Summary, Error> {
        let existing = tracking::read(self.forge)?;
        // Without the issue every project looks new: `link-update` would delete every folder.
        if existing.is_none() && matches!(mode, Mode::Update(_)) {
            return Err(Error::NoTrackingIssue);
        }
        let before = existing.map_or_else(Tracking::default, |(_, tracking)| tracking);
        let cavities = self.ngkarst.cavities()?;
        let mut pass = Pass::default();
        let total = projects.len();
        // A path that the issue cannot hold stops its project, before any call (rule S-33).
        let (projects, refused): (Vec<&ProjectInfo>, Vec<&ProjectInfo>) = projects
            .iter()
            .partition(|project| !project.thconfig.contains(['|', '`', '\n', '\r']));
        refuse(&mut pass, &refused);
        let (renames, left_to_update): (Renames<'_>, Renames<'_>) = match mode {
            Mode::Init(renames) => (&[], renames),
            Mode::Update(options) => (&options.renames, &[]),
        };
        let mut handled_gone: Vec<&str> = Vec::new();
        for project in &projects {
            if left_to_update.iter().any(|(from, to)| {
                *to == project.thconfig
                    && row_of(&before, from).is_some()
                    && row_of(&before, &project.thconfig).is_none_or(|row| is_blank(&row))
            }) {
                keep_state(&mut pass, &before, &project.thconfig);
                pass.summary.tally.add(Kind::Left);
                pass.leave(Kind::Left, &project.thconfig, 0);
                continue;
            }
            let rename = renames
                .iter()
                .find(|(_, to)| *to == project.thconfig)
                .filter(|(from, _)| {
                    // The new path has no link yet, or a blank row that an earlier try left.
                    row_of(&before, from)
                        .is_some_and(|row| row.cavity.is_some() || row.do_not_publish)
                        && row_of(&before, &project.thconfig).is_none_or(|row| is_blank(&row))
                });
            let mut row = row_of(&before, &project.thconfig);
            if let Some((from, _)) = rename {
                // A renamed `thconfig` takes the link of its old path (rule L-24).
                row = row_of(&before, from);
                if let Some(row) = row.as_mut() {
                    RENAMED.clone_into(&mut row.last_run);
                }
                handled_gone.push(from);
                match self.rename_folder(&mut pass, &cavities, from, &project.thconfig) {
                    Err(state) => {
                        // The link stays on the old row: the next pass tries again.
                        pass.summary.errors += 1;
                        pass.summary.tally.add(Kind::Error);
                        pass.summary
                            .lines
                            .push(format!("{}: {state}", project.thconfig));
                        pass.found.push((project.thconfig.clone(), state));
                        // `absent` would hide the folder of the old row: keep its state.
                        if let Some(old) = row_of(&before, from) {
                            pass.edits.push(Edit::SetState {
                                thconfig: from.clone(),
                                state: old.last_run,
                            });
                        }
                        continue;
                    }
                    Ok(()) => pass.edits.push(Edit::MoveRow {
                        from: from.clone(),
                        to: project.thconfig.clone(),
                    }),
                }
                if self.dry_run {
                    // The folder has no new reference yet: do not report a creation.
                    let state = row.as_ref().and_then(applied_marker).unwrap_or_default();
                    pass.summary
                        .tally
                        .add(row.as_ref().map_or(Kind::Linked, settled_kind));
                    pass.found.push((project.thconfig.clone(), state));
                    continue;
                }
            }
            let outcome = self.project(&mut pass, &cavities, project, row.as_ref(), mode);
            pass.summary.tally.add(outcome.kind);
            if outcome.failed {
                pass.summary.errors += 1;
                pass.summary
                    .lines
                    .push(format!("{}: {}", project.thconfig, outcome.state));
            }
            pass.found.push((project.thconfig.clone(), outcome.state));
        }
        self.rows_that_left(
            &mut pass,
            &before,
            &cavities,
            &projects,
            &handled_gone,
            mode,
        );
        // `link-init` never moves a commit that exists: the renames and the deletions since that
        // commit are the work of `link-update`. An issue without commit has no such work, so
        // `link-init` sets it (rule L-27).
        let head = if matches!(mode, Mode::Init(_)) && before.last_commit.is_some() {
            None
        } else {
            head
        };
        self.write(pass, total, head)
    }

    /// The rows whose project left Git. `link-update` deletes their folder; `link-init` keeps
    /// them as they are: `absent` would hide their folder from `link-update`.
    fn rows_that_left(
        &self,
        pass: &mut Pass,
        before: &Tracking,
        cavities: &[Cavity],
        projects: &[&ProjectInfo],
        handled_gone: &[&str],
        mode: &Mode,
    ) {
        for link in &before.links {
            if projects
                .iter()
                .any(|project| project.thconfig == link.thconfig)
            {
                continue;
            }
            if matches!(mode, Mode::Init(_)) {
                pass.edits.push(Edit::SetState {
                    thconfig: link.thconfig.clone(),
                    state: link.last_run.clone(),
                });
            } else if (self.exists)(&link.thconfig) {
                // The file is in the repository, but it is no project: keep the folder.
                pass.edits.push(Edit::SetState {
                    thconfig: link.thconfig.clone(),
                    state: "not a project".to_owned(),
                });
            } else if matches!(mode, Mode::Update(options) if options.no_history) {
                // Without a processed commit, a rename looks like a deletion: do not delete.
                pass.edits.push(Edit::SetState {
                    thconfig: link.thconfig.clone(),
                    state: link.last_run.clone(),
                });
                pass.summary.errors += 1;
                pass.summary.lines.push(format!(
                    "{}: error: no commit was processed yet, the folder is not deleted: fix \
                     the errors, then run `link-init` again: it sets the commit",
                    link.thconfig
                ));
            } else if projects.is_empty() {
                // No project at all while the issue has rows: a wrong or incomplete checkout.
                // A deletion here would empty every folder of ngkarst (rule L-22).
                pass.edits.push(Edit::SetState {
                    thconfig: link.thconfig.clone(),
                    state: link.last_run.clone(),
                });
                pass.summary.errors += 1;
                pass.summary.lines.push(format!(
                    "{}: error: no project found in the repository, nothing is deleted",
                    link.thconfig
                ));
            } else if link.last_run != ABSENT
                && !handled_gone.contains(&link.thconfig.as_str())
                && let Err(state) =
                    self.delete_folders(pass, cavities, &link.thconfig, "the thconfig is gone")
            {
                // `absent` would hide the failure: the next pass tries again.
                pass.edits.push(Edit::SetState {
                    thconfig: link.thconfig.clone(),
                    state,
                });
            }
        }
    }

    /// The writes of the end of the pass: the issue, once (rule S-34).
    fn write(
        &mut self,
        mut pass: Pass,
        projects: usize,
        head: Option<&str>,
    ) -> Result<Summary, Error> {
        let line = pass.summary.tally.line(projects, pass.summary.errors);
        pass.summary.lines.push(line);
        if self.dry_run {
            pass.summary
                .lines
                .push("dry run: nothing written".to_owned());
            return Ok(pass.summary);
        }
        // An incomplete pass is played again: the commit does not move (rule L-27).
        let commit = if pass.summary.errors == 0 { head } else { None };
        let edits = pass.edits;
        let synced =
            tracking::sync_with(self.forge, &pass.found, commit, self.language, |tracking| {
                apply_edits(tracking, edits);
            });
        let (issue, _, action) = match synced {
            Ok(done) => done,
            Err(error) => {
                // The folders of ngkarst may have changed: the report must not be lost.
                for line in &pass.summary.lines {
                    eprintln!("{line}");
                }
                return Err(error.into());
            }
        };
        pass.summary.lines.push(format!(
            "tracking issue #{}: {}",
            issue.number,
            action.word()
        ));
        pass.summary.issue = Some(action);
        Ok(pass.summary)
    }

    /// The work on one project.
    fn project(
        &mut self,
        pass: &mut Pass,
        cavities: &[Cavity],
        project: &ProjectInfo,
        row: Option<&Row>,
        mode: &Mode,
    ) -> Outcome {
        let update = match mode {
            Mode::Update(options) => Some(options),
            Mode::Init(_) => None,
        };
        let Some(row) = row else {
            // No row: a new project (rule L-22, last line). A folder of a deleted row goes.
            if update.is_some()
                && let Err(state) =
                    self.delete_folders(pass, cavities, &project.thconfig, "the row was removed")
            {
                // `delete_folders` counted and reported the error already.
                return Outcome::counted(state);
            }
            return self.decide(pass, cavities, project);
        };
        let waiting = row.cavity.is_none() && !row.do_not_publish;
        // A row that a failed deletion left in error, or whose cavity a human cleared, is played
        // again as a new project.
        if waiting
            && update.is_some()
            && (row.last_run.starts_with("error:") || row.last_run.starts_with("ok "))
        {
            if let Err(state) =
                self.delete_folders(pass, cavities, &project.thconfig, "the row was removed")
            {
                return Outcome::counted(state);
            }
            return self.decide(pass, cavities, project);
        }
        if waiting {
            // A row that Therion left undecided is decided again once Therion works.
            let undecided = update.is_none()
                && (row.proposals == 0 || row.last_run == "therion fails")
                // A cleared cavity or a failed deletion is the work of `link-update`: it deletes
                // the old folder first.
                && !row.last_run.starts_with("ok ")
                && !row.last_run.starts_with("error:")
                && !project.exports.is_empty();
            return if undecided {
                self.decide(pass, cavities, project)
            } else {
                let pending = update.is_none()
                    && (row.last_run.starts_with("ok ") || row.last_run.starts_with("error:"));
                let kind = if pending {
                    Kind::Left
                } else {
                    waiting_kind(row, project)
                };
                pass.leave(kind, &project.thconfig, row.proposals);
                Outcome::ok(kind, row.last_run.clone())
            };
        }
        let in_line = applied_marker(row).is_some_and(|marker| marker == row.last_run);
        let settled = settled_kind(row);
        let Some(options) = update else {
            // `link-init` leaves the rows that a human or an earlier pass settled.
            let kind = if in_line { settled } else { Kind::Left };
            if kind == Kind::Left {
                pass.leave(kind, &project.thconfig, 0);
            }
            return Outcome::ok(kind, row.last_run.clone());
        };
        if !options.all && in_line && !options.changed.contains(&project.thconfig) {
            return Outcome::ok(settled, row.last_run.clone());
        }
        let outcome = self.settle(pass, cavities, &project.thconfig, row);
        // A rename moves a link that was checked when a human wrote it.
        if !in_line && row.last_run != RENAMED && outcome.kind == Kind::Linked {
            self.check_clues(pass, cavities, project, row);
        }
        outcome
    }

    /// Warns if no clue points to the cavity that a human wrote (rule L-31). The names come first:
    /// Therion runs only if they do not agree.
    fn check_clues(
        &mut self,
        pass: &mut Pass,
        cavities: &[Cavity],
        project: &ProjectInfo,
        row: &Row,
    ) {
        let Some(cavity) = row.cavity.as_deref() else {
            return;
        };
        // The declaration of the `thconfig` is a clue too (rule L-11b).
        if project
            .declared
            .iter()
            .any(|uuid| uuid.eq_ignore_ascii_case(cavity))
        {
            return;
        }
        let mut facts = Facts {
            thconfig: project.thconfig.clone(),
            exports: project.exports.clone(),
            entrances: Vec::new(),
        };
        let supported = |facts: &Facts, entrances: &[Entrance]| {
            candidates(facts, cavities, entrances)
                .iter()
                .any(|candidate| candidate.uuid == cavity)
        };
        if supported(&facts, &[]) {
            return;
        }
        let entrances = match self.known_entrances(pass) {
            Err(error) => format!("ngkarst does not give its entrances: {error}"),
            Ok(known) if !known.iter().any(|entrance| is_placed_on(entrance, cavity)) => {
                "ngkarst has no position for an entrance of the cavity".to_owned()
            }
            Ok(known) => match self.entrances.entrances(project) {
                Ok(positions) if positions.is_empty() => {
                    "the project declares no entrance".to_owned()
                }
                Ok(positions) => {
                    facts.entrances = positions;
                    if supported(&facts, known) {
                        return;
                    }
                    format!("no entrance within {MAX_DISTANCE_METRES} m")
                }
                Err(NoEntrances::NotGeoreferenced) => "the project is not georeferenced".to_owned(),
                Err(NoEntrances::Failed(reason)) => {
                    format!("Therion fails: {}", thkit_visit::summary_line(&reason))
                }
            },
        };
        pass.summary.lines.push(format!(
            "{}: warning: no clue supports the link to {}: the names of the directory and of the \
             exports do not agree with it, {}; check the cavity in the tracking issue",
            project.thconfig,
            cavity_text(cavities, cavity),
            code_safe(&entrances)
        ));
    }

    /// The entrances of ngkarst, read once in a pass.
    fn known_entrances<'p>(&self, pass: &'p mut Pass) -> Result<&'p [Entrance], NgkError> {
        if pass.ngkarst_entrances.is_none() {
            pass.ngkarst_entrances = Some(self.ngkarst.entrances()?);
        }
        Ok(pass.ngkarst_entrances.as_deref().unwrap_or_default())
    }

    /// Brings the folder of a row in line with it (rules L-22, L-23).
    fn settle(
        &mut self,
        pass: &mut Pass,
        cavities: &[Cavity],
        thconfig: &str,
        row: &Row,
    ) -> Outcome {
        let reference = reference(self.repository, thconfig);
        if reference.chars().count() > MAX_REFERENCE {
            return Outcome::error(&format!(
                "the reference is longer than {MAX_REFERENCE} characters"
            ));
        }
        let folders = match self.ngkarst.find_folders(&reference) {
            Ok(folders) => folders,
            Err(error) => return Outcome::error(&error),
        };
        if folders.len() > 1 {
            return Outcome::error(&format!(
                "{} folders have the reference {reference}",
                folders.len()
            ));
        }
        if row.do_not_publish {
            if let Some(folder) = folders.first() {
                if !self.dry_run
                    && let Err(error) = self.ngkarst.delete_folder(&folder.uuid)
                {
                    return Outcome::error(&error);
                }
                pass.summary.lines.push(format!(
                    "{thconfig}: {} the folder {} (not published)",
                    self.verb("delete", "deleted"),
                    folder_text(cavities, folder)
                ));
            }
            return Outcome::ok(Kind::NotPublished, "not published");
        }
        let Some(cavity) = row.cavity.as_deref() else {
            return Outcome::ok(Kind::Waiting, row.last_run.clone());
        };
        if !cavities.iter().any(|known| known.uuid == cavity) {
            pass.summary.errors += 1;
            pass.summary
                .lines
                .push(format!("{thconfig}: the cavity {cavity} is not in ngkarst"));
            return Outcome::ok(Kind::Error, "cavity not found");
        }
        let marker = format!("ok {cavity}");
        match folders.first() {
            None => {
                let title = title(thconfig);
                let place = format!("on the cavity {}", cavity_text(cavities, cavity));
                let line = if self.dry_run {
                    format!("would create the folder `{}` {place}", code_safe(&title))
                } else {
                    match self.ngkarst.create_folder(cavity, &title, &reference) {
                        Ok(folder) => format!(
                            "created the folder `{}` ({}) {place}",
                            code_safe(&title),
                            folder.uuid
                        ),
                        Err(error) => return Outcome::error(&error),
                    }
                };
                pass.summary.lines.push(format!("{thconfig}: {line}"));
            }
            Some(folder) if folder.cavity.as_deref() != Some(cavity) => {
                if !self.dry_run
                    && let Err(error) = self.ngkarst.move_folder(&folder.uuid, cavity)
                {
                    return Outcome::error(&error);
                }
                pass.summary.lines.push(format!(
                    "{thconfig}: {} the folder {} to the cavity {}",
                    self.verb("move", "moved"),
                    folder_text(cavities, folder),
                    cavity_text(cavities, cavity)
                ));
            }
            Some(_) => {}
        }
        Outcome::ok(Kind::Linked, marker)
    }

    /// The decision of `link-init` for one project (rules L-10 to L-12, L-11b).
    fn decide(&mut self, pass: &mut Pass, cavities: &[Cavity], project: &ProjectInfo) -> Outcome {
        if project.exports.is_empty() {
            pass.summary
                .lines
                .push(format!("{}: no export", project.thconfig));
            return Outcome::ok(Kind::NoExport, "no export");
        }
        // A declared cavity that ngkarst has decides alone: no other clue, no Therion (rule L-11b).
        let refused = match declared(&project.declared, cavities) {
            Declared::Known(candidate) => return self.link(pass, cavities, project, candidate),
            Declared::Refused(reason, list) => {
                pass.summary.lines.push(format!(
                    "{}: no link: {}",
                    project.thconfig,
                    plain(&reason)
                ));
                Some(list)
            }
            Declared::Nothing => None,
        };
        if let Err(error) = self.known_entrances(pass) {
            return Outcome::error(&error);
        }
        let (positions, therion_failed) = match self.entrances.entrances(project) {
            Ok(positions) => (positions, false),
            // No position to read, and nothing wrong: the project gives no coordinates clue
            // (rule L-08).
            Err(NoEntrances::NotGeoreferenced) => {
                pass.summary.lines.push(format!(
                    "{}: no entrance: the project is not georeferenced",
                    project.thconfig
                ));
                (Vec::new(), false)
            }
            Err(NoEntrances::Failed(reason)) => {
                pass.summary
                    .lines
                    .push(format!("{}: Therion fails: {reason}", project.thconfig));
                (Vec::new(), true)
            }
        };
        let facts = Facts {
            thconfig: project.thconfig.clone(),
            exports: project.exports.clone(),
            entrances: positions,
        };
        let unlinked = |kind: Kind, text: &str| {
            if therion_failed {
                Outcome::ok(Kind::TherionFails, "therion fails")
            } else {
                Outcome::ok(kind, text)
            }
        };
        // Without the entrances the clues are incomplete: a link would rest on a part of them
        // (rule L-09).
        // A declaration that cannot be linked forbids a link too (rule L-11b).
        let decision = match decide(candidates(
            &facts,
            cavities,
            pass.ngkarst_entrances.as_deref().unwrap_or_default(),
        )) {
            Decision::Link(candidate) if therion_failed || refused.is_some() => {
                Decision::Propose(vec![candidate])
            }
            other => other,
        };
        let decision = match (refused, decision) {
            (Some(list), Decision::Propose(others)) => {
                Decision::Propose(with_declared(list, others))
            }
            (Some(list), Decision::NoCandidate) => {
                Decision::Propose(with_declared(list, Vec::new()))
            }
            (_, other) => other,
        };
        match decision {
            Decision::Link(candidate) => self.link(pass, cavities, project, candidate),
            Decision::Propose(list) => {
                propose(pass, &project.thconfig, &list);
                unlinked(Kind::Waiting, "waiting")
            }
            Decision::NoCandidate => {
                pass.summary
                    .lines
                    .push(format!("{}: no candidate", project.thconfig));
                unlinked(Kind::NoCandidate, "no candidate")
            }
        }
    }

    /// Writes the link of a project to a candidate and brings its folder in line (rules L-11,
    /// L-11b and L-15).
    fn link(
        &mut self,
        pass: &mut Pass,
        cavities: &[Cavity],
        project: &ProjectInfo,
        candidate: Candidate,
    ) -> Outcome {
        pass.summary.lines.push(format!(
            "{}: link to {} ({}): {}",
            project.thconfig,
            code_safe(&candidate.name),
            candidate.uuid,
            candidate.clue_text()
        ));
        pass.edits.push(Edit::SetCavity {
            thconfig: project.thconfig.clone(),
            uuid: candidate.uuid.clone(),
        });
        let row = Row {
            cavity: Some(candidate.uuid),
            do_not_publish: false,
            last_run: String::new(),
            proposals: 0,
        };
        self.settle(pass, cavities, &project.thconfig, &row)
    }

    /// The folder of a renamed `thconfig` takes the new reference (rule L-24). `Err` gives the
    /// state of the row: the rename failed, and the link must not move.
    fn rename_folder(
        &self,
        pass: &mut Pass,
        cavities: &[Cavity],
        from: &str,
        to: &str,
    ) -> Result<(), String> {
        let old = reference(self.repository, from);
        let new = reference(self.repository, to);
        if new.chars().count() > MAX_REFERENCE {
            return Err(format!(
                "error: the reference is longer than {MAX_REFERENCE} characters"
            ));
        }
        match self.ngkarst.find_folders(&old) {
            Ok(folders) if folders.len() == 1 => {
                if !self.dry_run
                    && let Err(error) = self.ngkarst.set_folder_reference(&folders[0].uuid, &new)
                {
                    return Err(Outcome::error(&error).state);
                }
                pass.summary.lines.push(format!(
                    "{to}: {} the rename of {from} in the folder {}",
                    self.verb("follow", "followed"),
                    folder_text(cavities, &folders[0])
                ));
                Ok(())
            }
            Ok(folders) if folders.len() > 1 => Err(Outcome::error(&format!(
                "{} folders have the reference {old}",
                folders.len()
            ))
            .state),
            Ok(_) => Ok(()),
            Err(error) => Err(Outcome::error(&error).state),
        }
    }

    /// Deletes the folder of a `thconfig`, if exactly one has its reference (rule L-23). `Err`
    /// gives the state of the row.
    fn delete_folders(
        &self,
        pass: &mut Pass,
        cavities: &[Cavity],
        thconfig: &str,
        why: &str,
    ) -> Result<(), String> {
        let reference = reference(self.repository, thconfig);
        let failed = |pass: &mut Pass, state: String| {
            pass.summary.errors += 1;
            pass.summary.lines.push(format!("{thconfig}: {state}"));
            Err(state)
        };
        match self.ngkarst.find_folders(&reference) {
            Ok(folders) if folders.len() == 1 => {
                if !self.dry_run
                    && let Err(error) = self.ngkarst.delete_folder(&folders[0].uuid)
                {
                    return failed(pass, Outcome::error(&error).state);
                }
                pass.summary.lines.push(format!(
                    "{thconfig}: {} the folder {} ({why})",
                    self.verb("delete", "deleted"),
                    folder_text(cavities, &folders[0])
                ));
                Ok(())
            }
            Ok(folders) if folders.len() > 1 => failed(
                pass,
                Outcome::error(&format!(
                    "{} folders have the reference {reference}",
                    folders.len()
                ))
                .state,
            ),
            Ok(_) => Ok(()),
            Err(error) => failed(pass, Outcome::error(&error).state),
        }
    }

    /// The verb of an action: the action is done when the report tells it, or a dry run only says
    /// what a pass would do.
    fn verb(&self, infinitive: &str, past: &str) -> String {
        if self.dry_run {
            format!("would {infinitive}")
        } else {
            past.to_owned()
        }
    }
}

/// Reports the proposals of a project and writes them in the issue (rule L-12).
fn propose(pass: &mut Pass, thconfig: &str, list: &[Candidate]) {
    pass.summary.lines.push(format!(
        "{thconfig}: waiting for a human, {} proposals:",
        list.len()
    ));
    for candidate in list {
        pass.summary.lines.push(format!(
            "  {} ({}): {}",
            candidate.uuid,
            plain(&candidate.name),
            candidate.clue_text()
        ));
    }
    let texts = list
        .iter()
        .map(|candidate| {
            let name = plain(&candidate.name);
            format!(" → {} ({name}) — {}", candidate.uuid, candidate.clue_text())
        })
        .collect();
    pass.edits.push(Edit::SetProposals {
        thconfig: thconfig.to_owned(),
        texts,
    });
}

/// The target of a pending rename keeps the state that an earlier pass wrote (rule L-24).
fn keep_state(pass: &mut Pass, before: &Tracking, thconfig: &str) {
    if let Some(row) = row_of(before, thconfig) {
        pass.edits.push(Edit::SetState {
            thconfig: thconfig.to_owned(),
            state: row.last_run,
        });
    }
}

/// A row without cavity, choice or proposal: nothing a human or `link-init` decided.
fn is_blank(row: &Row) -> bool {
    row.cavity.is_none() && !row.do_not_publish && row.proposals == 0
}

fn row_of(tracking: &Tracking, thconfig: &str) -> Option<Row> {
    let link = tracking
        .links
        .iter()
        .find(|link| link.thconfig == thconfig)?;
    Some(Row {
        cavity: link.cavity.as_ref().map(|cavity| cavity.uuid.clone()),
        do_not_publish: link.do_not_publish,
        last_run: link.last_run.clone(),
        proposals: tracking
            .proposals
            .iter()
            .filter(|proposal| proposal.thconfig == thconfig)
            .count(),
    })
}

fn apply_edits(tracking: &mut Tracking, edits: Vec<Edit>) {
    for edit in edits {
        match edit {
            Edit::MoveRow { from, to } => {
                let Some(position) = tracking.links.iter().position(|link| link.thconfig == from)
                else {
                    continue;
                };
                let old = tracking.links.remove(position);
                if let Some(link) = tracking.links.iter_mut().find(|link| link.thconfig == to) {
                    link.cavity = old.cavity;
                    link.do_not_publish = old.do_not_publish;
                }
                for proposal in &mut tracking.proposals {
                    if proposal.thconfig == from {
                        proposal.thconfig.clone_from(&to);
                    }
                }
            }
            Edit::SetState { thconfig, state } => {
                if let Some(link) = tracking
                    .links
                    .iter_mut()
                    .find(|link| link.thconfig == thconfig)
                {
                    link.last_run = state;
                }
            }
            Edit::SetCavity { thconfig, uuid } => {
                // A linked project has no proposal left.
                tracking
                    .proposals
                    .retain(|proposal| proposal.thconfig != thconfig);
                if let Some(link) = tracking
                    .links
                    .iter_mut()
                    .find(|link| link.thconfig == thconfig)
                {
                    link.cavity = Some(CavityRef {
                        text: uuid.clone(),
                        uuid,
                    });
                }
            }
            Edit::SetProposals { thconfig, texts } => {
                // A box that a human ticked stays ticked for the same proposal (S-30).
                let ticked: Vec<String> = tracking
                    .proposals
                    .iter()
                    .filter(|proposal| proposal.thconfig == thconfig && proposal.accepted)
                    .map(|proposal| proposal.text.clone())
                    .collect();
                tracking
                    .proposals
                    .retain(|proposal| proposal.thconfig != thconfig);
                tracking
                    .proposals
                    .extend(texts.into_iter().map(|text| Proposal {
                        accepted: ticked.contains(&text),
                        thconfig: thconfig.clone(),
                        text,
                    }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use thkit_forge::tracking::{CavityRef, Link, Proposal, SyncAction, Tracking};
    use thkit_forge::{ChangedFile, Comment, Error as ForgeError, Forge, Issue};
    use thkit_ngkarst::{Cavity, Entrance, Error as NgkError, Folder, Position};

    use super::{Edit, Engine, Mode, UpdateOptions, apply_edits};
    use crate::link::run::parse_name_status;
    use crate::link::{EntranceSource, Ngkarst, NoEntrances, ProjectInfo};

    const REPO: &str = "o/r";
    const P9: &str = "0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09";
    const Z1: &str = "1c8d3b7f-3a4e-4d2c-8b9f-6e5a4d3c2b1a";
    const HEAD: &str = "05089e17f58bd5de8fa204407989558f92404647";

    #[derive(Default)]
    struct Forges {
        issue: RefCell<Option<Issue>>,
        writes: RefCell<usize>,
    }

    impl Forge for Forges {
        fn issue(&self, _: u64) -> Result<Issue, ForgeError> {
            Err(ForgeError::Transport("unused".to_owned()))
        }
        fn find_open_issue(&self, marker: &str) -> Result<Option<Issue>, ForgeError> {
            Ok(self
                .issue
                .borrow()
                .clone()
                .filter(|issue| issue.body.contains(marker)))
        }
        fn create_issue(&self, title: &str, body: &str) -> Result<Issue, ForgeError> {
            *self.writes.borrow_mut() += 1;
            let issue = Issue {
                number: 1,
                title: title.to_owned(),
                body: body.to_owned(),
                url: "https://forge/o/r/issues/1".to_owned(),
                updated_at: "t".to_owned(),
            };
            *self.issue.borrow_mut() = Some(issue.clone());
            Ok(issue)
        }
        fn update_issue_body(&self, _: u64, body: &str) -> Result<Issue, ForgeError> {
            *self.writes.borrow_mut() += 1;
            let mut issue = self.issue.borrow().clone().unwrap();
            body.clone_into(&mut issue.body);
            *self.issue.borrow_mut() = Some(issue.clone());
            Ok(issue)
        }
        fn pr_comments(&self, _: u64) -> Result<Vec<Comment>, ForgeError> {
            Err(ForgeError::Transport("unused".to_owned()))
        }
        fn create_pr_comment(&self, _: u64, _: &str) -> Result<Comment, ForgeError> {
            Err(ForgeError::Transport("unused".to_owned()))
        }
        fn update_pr_comment(&self, _: u64, _: &str) -> Result<Comment, ForgeError> {
            Err(ForgeError::Transport("unused".to_owned()))
        }
        fn changed_files(&self, _: &str, _: &str) -> Result<Vec<ChangedFile>, ForgeError> {
            Err(ForgeError::Transport("unused".to_owned()))
        }
    }

    impl Forges {
        fn tracking(&self) -> Tracking {
            Tracking::parse(&self.issue.borrow().clone().unwrap().body).unwrap()
        }

        /// An issue that holds these rows: path, cavity, box, last run.
        fn with_rows(rows: &[(&str, Option<&str>, bool, &str)], proposals: &[&str]) -> Self {
            let forge = Self::default();
            let mut tracking = Tracking::default();
            for (thconfig, cavity, do_not_publish, last_run) in rows {
                tracking.links.push(Link {
                    thconfig: (*thconfig).to_owned(),
                    cavity: cavity.map(|uuid| CavityRef {
                        text: uuid.to_owned(),
                        uuid: uuid.to_owned(),
                    }),
                    do_not_publish: *do_not_publish,
                    last_run: (*last_run).to_owned(),
                });
            }
            for thconfig in proposals {
                tracking.proposals.push(Proposal {
                    accepted: false,
                    thconfig: (*thconfig).to_owned(),
                    text: " → x (X) — y".to_owned(),
                });
            }
            tracking.last_commit = Some("aa".to_owned());
            forge.create_issue("t", &tracking.render()).unwrap();
            *forge.writes.borrow_mut() = 0;
            forge
        }
    }

    #[derive(Default)]
    struct Memory {
        cavities: Vec<Cavity>,
        entrances: Vec<Entrance>,
        folders: RefCell<Vec<Folder>>,
        calls: RefCell<Vec<String>>,
        /// How many times the folders were looked up.
        lookups: std::cell::Cell<usize>,
        /// Names of the calls that fail with a transport error.
        failing: Vec<&'static str>,
    }

    impl Memory {
        fn with_cavities(cavities: &[(&str, &str)]) -> Self {
            Self {
                cavities: cavities
                    .iter()
                    .map(|(uuid, name)| Cavity {
                        uuid: (*uuid).to_owned(),
                        name: (*name).to_owned(),
                        entrances: 1,
                    })
                    .collect(),
                ..Self::default()
            }
        }

        fn folder(self, thconfig: &str, cavity: &str) -> Self {
            let uuid = format!("f{}", self.folders.borrow().len());
            self.folders.borrow_mut().push(Folder {
                uuid,
                title: thconfig.to_owned(),
                reference: Some(format!("{REPO}#{thconfig}")),
                cavity: Some(cavity.to_owned()),
                locked: true,
            });
            self
        }

        fn failing(mut self, call: &'static str) -> Self {
            self.failing.push(call);
            self
        }

        fn check(&self, call: &str) -> Result<(), NgkError> {
            if self.failing.contains(&call) {
                return Err(NgkError::Transport(format!("{call} is down")));
            }
            Ok(())
        }

        fn writes(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl Ngkarst for Memory {
        fn cavities(&self) -> Result<Vec<Cavity>, NgkError> {
            Ok(self.cavities.clone())
        }
        fn entrances(&self) -> Result<Vec<Entrance>, NgkError> {
            self.check("entrances")?;
            Ok(self.entrances.clone())
        }
        fn find_folders(&self, reference: &str) -> Result<Vec<Folder>, NgkError> {
            self.lookups.set(self.lookups.get() + 1);
            self.check("find_folders")?;
            Ok(self
                .folders
                .borrow()
                .iter()
                .filter(|folder| folder.reference.as_deref() == Some(reference))
                .cloned()
                .collect())
        }
        fn create_folder(
            &self,
            cavity: &str,
            title: &str,
            reference: &str,
        ) -> Result<Folder, NgkError> {
            self.check("create_folder")?;
            self.calls
                .borrow_mut()
                .push(format!("create {cavity} {title} {reference}"));
            let uuid = format!("f{}", self.folders.borrow().len());
            let folder = Folder {
                uuid,
                title: title.to_owned(),
                reference: Some(reference.to_owned()),
                cavity: Some(cavity.to_owned()),
                locked: true,
            };
            self.folders.borrow_mut().push(folder.clone());
            Ok(folder)
        }
        fn move_folder(&self, folder: &str, cavity: &str) -> Result<Folder, NgkError> {
            self.check("move_folder")?;
            self.calls
                .borrow_mut()
                .push(format!("move {folder} {cavity}"));
            let mut folders = self.folders.borrow_mut();
            let found = folders
                .iter_mut()
                .find(|known| known.uuid == folder)
                .unwrap();
            found.cavity = Some(cavity.to_owned());
            Ok(found.clone())
        }
        fn set_folder_reference(&self, folder: &str, reference: &str) -> Result<Folder, NgkError> {
            self.check("set_folder_reference")?;
            self.calls
                .borrow_mut()
                .push(format!("reference {folder} {reference}"));
            let mut folders = self.folders.borrow_mut();
            let found = folders
                .iter_mut()
                .find(|known| known.uuid == folder)
                .unwrap();
            found.reference = Some(reference.to_owned());
            Ok(found.clone())
        }
        fn delete_folder(&self, folder: &str) -> Result<(), NgkError> {
            self.check("delete_folder")?;
            self.calls.borrow_mut().push(format!("delete {folder}"));
            self.folders
                .borrow_mut()
                .retain(|known| known.uuid != folder);
            Ok(())
        }
    }

    struct Positions(Vec<Position>);

    impl EntranceSource for Positions {
        fn entrances(&mut self, _: &ProjectInfo) -> Result<Vec<Position>, NoEntrances> {
            Ok(self.0.clone())
        }
    }

    fn project(thconfig: &str, exports: &[&str]) -> ProjectInfo {
        ProjectInfo {
            thconfig: thconfig.to_owned(),
            exports: exports.iter().map(|name| (*name).to_owned()).collect(),
            declared: Vec::new(),
        }
    }

    fn pass(
        forge: &Forges,
        ngkarst: &Memory,
        projects: &[ProjectInfo],
        mode: &Mode,
        dry_run: bool,
    ) -> super::Summary {
        let mut source = Positions(Vec::new());
        Engine {
            forge,
            ngkarst,
            entrances: &mut source,
            repository: REPO,
            language: thkit_forge::Language::default(),
            dry_run,
            exists: &|path| path == EXISTING,
        }
        .run(projects, Some(HEAD), mode)
        .unwrap()
    }

    fn update() -> Mode {
        Mode::Update(UpdateOptions::default())
    }

    const EXISTING: &str = "zone/fragment/thconfig";
    const P9_CONFIG: &str = "zone-5/P9/cavite.thconfig";
    const Z1_CONFIG: &str = "zone-7/Z1/thconfig";

    #[test]
    fn init_links_a_sure_project_and_makes_the_others_wait() {
        let forge = Forges::default();
        let ngkarst = Memory::with_cavities(&[
            (P9, "Gouffre Bournillon P9"),
            (Z1, "Gouffre Martel A2"),
            ("u3", "Gouffre Martel A3"),
        ]);
        let projects = [
            project(P9_CONFIG, &["bournillon-p9"]),
            project("zone-8/martel/thconfig", &["plan"]),
            project("zone-9/xyz/thconfig", &["xyz"]),
            project("zone-9/none/thconfig", &[]),
        ];
        let summary = pass(&forge, &ngkarst, &projects, &Mode::Init(Vec::new()), false);
        assert_eq!(summary.errors, 0);
        assert_eq!(summary.issue, Some(SyncAction::Created));
        assert_eq!(
            ngkarst.writes(),
            [format!("create {P9} P9/cavite.thconfig {REPO}#{P9_CONFIG}")]
        );
        let tracking = forge.tracking();
        let row = |path: &str| tracking.links.iter().find(|l| l.thconfig == path).unwrap();
        assert_eq!(row(P9_CONFIG).cavity.as_ref().unwrap().uuid, P9);
        assert_eq!(row(P9_CONFIG).last_run, format!("ok {P9}"));
        assert!(row("zone-8/martel/thconfig").cavity.is_none());
        assert_eq!(row("zone-8/martel/thconfig").last_run, "waiting");
        assert_eq!(row("zone-9/xyz/thconfig").last_run, "no candidate");
        assert_eq!(row("zone-9/none/thconfig").last_run, "no export");
        // Two candidates wait: two proposals, no folder.
        assert_eq!(
            tracking
                .proposals
                .iter()
                .filter(|proposal| proposal.thconfig == "zone-8/martel/thconfig")
                .count(),
            2
        );
        assert_eq!(tracking.last_commit.as_deref(), Some(HEAD));
    }

    #[test]
    fn a_dry_run_writes_nothing() {
        let forge = Forges::default();
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
        let summary = pass(
            &forge,
            &ngkarst,
            &[project(P9_CONFIG, &["martel-p9"])],
            &Mode::Init(Vec::new()),
            true,
        );
        assert!(forge.issue.borrow().is_none());
        assert_eq!(*forge.writes.borrow(), 0);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert!(
            summary
                .lines
                .iter()
                .any(|line| line.contains("would create the folder"))
        );
        assert_eq!(summary.lines.last().unwrap(), "dry run: nothing written");
    }

    #[test]
    fn init_keeps_the_rows_that_are_settled_and_the_proposals_that_wait() {
        let forge = Forges::with_rows(
            &[
                (P9_CONFIG, Some(Z1), false, "ok x"),
                (Z1_CONFIG, None, true, "not published"),
                ("a/b/thconfig", None, false, "waiting"),
            ],
            &["a/b/thconfig"],
        );
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9"), (Z1, "Z1")]);
        let projects = [
            project(P9_CONFIG, &["martel-p9"]),
            project(Z1_CONFIG, &["z1"]),
            project("a/b/thconfig", &["b"]),
        ];
        let summary = pass(&forge, &ngkarst, &projects, &Mode::Init(Vec::new()), false);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert_eq!(summary.tally.waiting, 1);
        let tracking = forge.tracking();
        let settled = tracking
            .links
            .iter()
            .find(|link| link.thconfig == P9_CONFIG)
            .unwrap();
        assert_eq!(settled.cavity.as_ref().unwrap().uuid, Z1);
        assert_eq!(tracking.proposals.len(), 1);
    }

    #[test]
    fn update_creates_the_folder_of_a_row_that_a_human_filled_then_does_nothing() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, "waiting")], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
        let projects = [project(P9_CONFIG, &["martel-p9"])];
        let summary = pass(&forge, &ngkarst, &projects, &update(), false);
        assert_eq!(summary.errors, 0);
        assert_eq!(ngkarst.writes().len(), 1);
        assert_eq!(forge.tracking().links[0].last_run, format!("ok {P9}"));
        assert_eq!(forge.tracking().last_commit.as_deref(), Some(HEAD));

        // A second pass changes nothing: no call that writes, no write of the issue.
        let writes = *forge.writes.borrow();
        let summary = pass(&forge, &ngkarst, &projects, &update(), false);
        assert_eq!(ngkarst.writes().len(), 1);
        assert_eq!(*forge.writes.borrow(), writes);
        assert_eq!(summary.issue, Some(SyncAction::Unchanged));
    }

    #[test]
    fn all_and_changed_play_a_row_again_that_is_in_line() {
        // The row says `ok`, but the folder is gone from ngkarst.
        let rows = [(P9_CONFIG, Some(P9), false, format!("ok {P9}"))];
        let rows: Vec<_> = rows
            .iter()
            .map(|(a, b, c, d)| (*a, *b, *c, d.as_str()))
            .collect();
        let projects = [project(P9_CONFIG, &["martel-p9"])];
        let cavities = [(P9, "Gouffre Martel P9")];

        let forge = Forges::with_rows(&rows, &[]);
        let ngkarst = Memory::with_cavities(&cavities);
        pass(&forge, &ngkarst, &projects, &update(), false);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());

        let forge = Forges::with_rows(&rows, &[]);
        let ngkarst = Memory::with_cavities(&cavities);
        let all = Mode::Update(UpdateOptions {
            all: true,
            ..UpdateOptions::default()
        });
        pass(&forge, &ngkarst, &projects, &all, false);
        assert_eq!(ngkarst.writes().len(), 1);

        let forge = Forges::with_rows(&rows, &[]);
        let ngkarst = Memory::with_cavities(&cavities);
        let changed = Mode::Update(UpdateOptions {
            changed: vec![P9_CONFIG.to_owned()],
            ..UpdateOptions::default()
        });
        pass(&forge, &ngkarst, &projects, &changed, false);
        assert_eq!(ngkarst.writes().len(), 1);
    }

    #[test]
    fn update_moves_the_folder_when_the_cavity_changes() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(Z1), false, &format!("ok {P9}"))], &[]);
        let ngkarst =
            Memory::with_cavities(&[(P9, "Gouffre Martel P9"), (Z1, "Z1")]).folder(P9_CONFIG, P9);
        pass(
            &forge,
            &ngkarst,
            &[project(P9_CONFIG, &["martel-p9"])],
            &update(),
            false,
        );
        assert_eq!(ngkarst.writes(), [format!("move f0 {Z1}")]);
        assert_eq!(forge.tracking().links[0].last_run, format!("ok {Z1}"));
    }

    #[test]
    fn update_deletes_the_folder_of_a_project_that_is_not_published() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), true, &format!("ok {P9}"))], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        pass(
            &forge,
            &ngkarst,
            &[project(P9_CONFIG, &["martel-p9"])],
            &update(),
            false,
        );
        assert_eq!(ngkarst.writes(), ["delete f0"]);
        assert_eq!(forge.tracking().links[0].last_run, "not published");
        // The folder is gone: a second pass does not even look for it.
        let lookups = ngkarst.lookups.get();
        pass(
            &forge,
            &ngkarst,
            &[project(P9_CONFIG, &["martel-p9"])],
            &update(),
            false,
        );
        assert_eq!(ngkarst.writes().len(), 1);
        assert_eq!(ngkarst.lookups.get(), lookups);
    }

    #[test]
    fn update_follows_a_renamed_thconfig() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, &format!("ok {P9}"))], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let new = "zone-5/P9/topo.thconfig";
        let mode = Mode::Update(UpdateOptions {
            all: false,
            renames: vec![(P9_CONFIG.to_owned(), new.to_owned())],
            changed: vec![new.to_owned()],
            no_history: false,
        });
        let summary = pass(
            &forge,
            &ngkarst,
            &[project(new, &["martel-p9"])],
            &mode,
            false,
        );
        assert_eq!(summary.errors, 0, "{:?}", summary.lines);
        assert_eq!(ngkarst.writes(), [format!("reference f0 {REPO}#{new}")]);
        let tracking = forge.tracking();
        assert_eq!(tracking.links.len(), 1);
        assert_eq!(tracking.links[0].thconfig, new);
        assert_eq!(tracking.links[0].cavity.as_ref().unwrap().uuid, P9);
        assert_eq!(tracking.links[0].last_run, format!("ok {P9}"));
    }

    #[test]
    fn update_deletes_the_folder_of_a_thconfig_that_left_git_and_marks_the_row() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, &format!("ok {P9}"))], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let other = [project(Z1_CONFIG, &[])];
        pass(&forge, &ngkarst, &other, &update(), false);
        assert_eq!(ngkarst.writes(), ["delete f0"]);
        assert_eq!(forge.tracking().links[0].last_run, "absent");
        // The row stays and is not worked twice: no write and no lookup.
        let lookups = ngkarst.lookups.get();
        pass(&forge, &ngkarst, &other, &update(), false);
        assert_eq!(ngkarst.writes().len(), 1);
        assert_eq!(ngkarst.lookups.get(), lookups);
    }

    #[test]
    fn update_deletes_the_folder_of_a_row_that_a_human_removed() {
        let forge = Forges::with_rows(&[], &[]);
        let ngkarst =
            Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder("zone/gone/thconfig", P9);
        pass(
            &forge,
            &ngkarst,
            &[project("zone/gone/thconfig", &[])],
            &update(),
            false,
        );
        assert_eq!(ngkarst.writes(), ["delete f0"]);
    }

    #[test]
    fn a_cavity_missing_from_ngkarst_deletes_nothing_and_keeps_the_commit() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(Z1), false, "waiting")], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let summary = pass(
            &forge,
            &ngkarst,
            &[project(P9_CONFIG, &["martel-p9"])],
            &update(),
            false,
        );
        assert_eq!(summary.errors, 1);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        let tracking = forge.tracking();
        assert_eq!(tracking.links[0].last_run, "cavity not found");
        // The commit does not move: the pass is played again (rule L-27).
        assert_eq!(tracking.last_commit.as_deref(), Some("aa"));
    }

    #[test]
    fn two_folders_with_one_reference_are_an_error_and_nothing_is_deleted() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(Z1), false, "waiting")], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Martel P9"), (Z1, "Z1")])
            .folder(P9_CONFIG, P9)
            .folder(P9_CONFIG, Z1);
        let summary = pass(
            &forge,
            &ngkarst,
            &[project(P9_CONFIG, &["martel-p9"])],
            &update(),
            false,
        );
        assert_eq!(summary.errors, 1);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert!(
            forge.tracking().links[0]
                .last_run
                .starts_with("error: 2 folders")
        );
    }

    #[test]
    fn reads_the_renames_of_git() {
        let options = parse_name_status(
            "M\0a/thconfig\0R100\0old/thconfig\0new/thconfig\0D\0gone/thconfig\0A\0n th/thconfig\0",
        );
        assert_eq!(
            options.renames,
            [("old/thconfig".to_owned(), "new/thconfig".to_owned())]
        );
        assert_eq!(
            options.changed,
            [
                "a/thconfig",
                "new/thconfig",
                "gone/thconfig",
                "n th/thconfig"
            ]
        );
    }

    struct Failing(Vec<Position>, bool);

    impl EntranceSource for Failing {
        fn entrances(&mut self, _: &ProjectInfo) -> Result<Vec<Position>, NoEntrances> {
            if self.1 {
                Err(NoEntrances::Failed("therion not found".to_owned()))
            } else {
                Ok(self.0.clone())
            }
        }
    }

    fn pass_with(
        forge: &Forges,
        ngkarst: &Memory,
        source: &mut dyn EntranceSource,
        projects: &[ProjectInfo],
        mode: &Mode,
        dry_run: bool,
    ) -> Result<super::Summary, crate::Error> {
        Engine {
            forge,
            ngkarst,
            entrances: source,
            repository: REPO,
            language: thkit_forge::Language::default(),
            dry_run,
            exists: &|path| path == EXISTING,
        }
        .run(projects, Some(HEAD), mode)
    }

    #[test]
    fn update_without_a_tracking_issue_deletes_nothing() {
        let forge = Forges::default();
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let result = pass_with(
            &forge,
            &ngkarst,
            &mut Positions(Vec::new()),
            &[project(P9_CONFIG, &["martel-p9"])],
            &update(),
            false,
        );
        assert!(matches!(result, Err(crate::Error::NoTrackingIssue)));
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert!(forge.issue.borrow().is_none());
    }

    #[test]
    fn a_failed_rename_keeps_the_link_on_the_old_row_and_is_tried_again() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, &format!("ok {P9}"))], &[]);
        let new = "zone-5/P9/topo.thconfig";
        let mode = Mode::Update(UpdateOptions {
            all: false,
            renames: vec![(P9_CONFIG.to_owned(), new.to_owned())],
            changed: vec![new.to_owned()],
            no_history: false,
        });
        let down = Memory::with_cavities(&[(P9, "Gouffre Martel P9")])
            .folder(P9_CONFIG, P9)
            .failing("set_folder_reference");
        let summary = pass(&forge, &down, &[project(new, &["martel-p9"])], &mode, false);
        assert_eq!(summary.errors, 1);
        // No second folder, and the old folder is not deleted.
        assert_eq!(down.writes(), Vec::<String>::new());
        let tracking = forge.tracking();
        let old = tracking
            .links
            .iter()
            .find(|l| l.thconfig == P9_CONFIG)
            .unwrap();
        assert_eq!(old.cavity.as_ref().unwrap().uuid, P9);
        assert_eq!(old.last_run, format!("ok {P9}"));
        let blank = tracking.links.iter().find(|l| l.thconfig == new).unwrap();
        assert!(blank.cavity.is_none());
        assert!(blank.last_run.starts_with("error:"));
        // The commit does not move, so the next pass sees the rename again and finishes it.
        let up = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let summary = pass(&forge, &up, &[project(new, &["martel-p9"])], &mode, false);
        assert_eq!(summary.errors, 0, "{:?}", summary.lines);
        assert_eq!(up.writes(), [format!("reference f0 {REPO}#{new}")]);
        let tracking = forge.tracking();
        assert_eq!(tracking.links.len(), 1);
        assert_eq!(tracking.links[0].thconfig, new);
        assert_eq!(tracking.links[0].cavity.as_ref().unwrap().uuid, P9);
    }

    #[test]
    fn a_dry_run_rename_says_follow_not_create() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, &format!("ok {P9}"))], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let new = "zone-5/P9/topo.thconfig";
        let mode = Mode::Update(UpdateOptions {
            all: false,
            renames: vec![(P9_CONFIG.to_owned(), new.to_owned())],
            changed: vec![new.to_owned()],
            no_history: false,
        });
        let summary = pass(
            &forge,
            &ngkarst,
            &[project(new, &["martel-p9"])],
            &mode,
            true,
        );
        let report = summary.lines.join("\n");
        assert!(report.contains("would follow the rename"), "{report}");
        assert!(!report.contains("create"), "{report}");
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
    }

    #[test]
    fn a_failed_deletion_of_a_gone_row_is_tried_again() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, &format!("ok {P9}"))], &[]);
        let down = Memory::with_cavities(&[(P9, "Gouffre Martel P9")])
            .folder(P9_CONFIG, P9)
            .failing("delete_folder");
        let other = [project(Z1_CONFIG, &[])];
        let summary = pass(&forge, &down, &other, &update(), false);
        assert_eq!(summary.errors, 1);
        assert!(forge.tracking().links[0].last_run.starts_with("error:"));
        let up = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let summary = pass(&forge, &up, &other, &update(), false);
        assert_eq!(summary.errors, 0);
        assert_eq!(up.writes(), ["delete f0"]);
        assert_eq!(forge.tracking().links[0].last_run, "absent");
    }

    #[test]
    fn a_path_that_the_issue_cannot_hold_stops_only_its_project() {
        let forge = Forges::with_rows(&[], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
        let projects = [
            project("zone/a|b/P9/thconfig", &["martel-p9"]),
            project(P9_CONFIG, &["martel-p9"]),
        ];
        let summary = pass(&forge, &ngkarst, &projects, &Mode::Init(Vec::new()), false);
        assert_eq!(summary.errors, 1);
        assert_eq!(ngkarst.writes().len(), 1);
        assert_eq!(forge.tracking().links.len(), 1);
    }

    #[test]
    fn a_reference_over_200_characters_is_an_error_of_its_row() {
        let long = format!("{}/P9/thconfig", "d".repeat(210));
        let forge = Forges::with_rows(&[(&long, Some(P9), false, "waiting")], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
        let summary = pass(
            &forge,
            &ngkarst,
            &[project(&long, &["martel-p9"])],
            &update(),
            false,
        );
        assert_eq!(summary.errors, 1);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert!(
            forge.tracking().links[0]
                .last_run
                .contains("longer than 200")
        );
    }

    #[test]
    fn a_dry_run_lists_the_candidates_of_a_waiting_project() {
        let forge = Forges::default();
        let ngkarst = Memory::with_cavities(&[(P9, "Martel A2"), (Z1, "Martel A3")]);
        let summary = pass(
            &forge,
            &ngkarst,
            &[project("zone/martel/thconfig", &["martel"])],
            &Mode::Init(Vec::new()),
            true,
        );
        let report = summary.lines.join("\n");
        assert!(
            report.contains(&format!("{P9} (Martel A2): directory « martel »")),
            "{report}"
        );
        assert!(report.contains(&format!("{Z1} (Martel A3)")), "{report}");
    }

    #[test]
    fn the_entrances_of_the_project_are_a_clue_and_a_failure_of_therion_is_said() {
        let mut ngkarst = Memory::with_cavities(&[(P9, "Gouffre Bournillon")]);
        ngkarst.entrances.push(Entrance {
            uuid: "e1".to_owned(),
            name: None,
            cavity: Some(thkit_ngkarst::CavityRef {
                uuid: P9.to_owned(),
                name: "Gouffre Bournillon".to_owned(),
            }),
            position: Some(Position {
                latitude: 45.0005,
                longitude: 6.0,
            }),
        });
        // One clue only: the entrance. The directory tells nothing.
        let alone = project("x/thconfig", &["plan"]);
        let forge = Forges::default();
        let mut near = Failing(
            vec![Position {
                latitude: 45.0,
                longitude: 6.0,
            }],
            false,
        );
        let summary = pass_with(
            &forge,
            &ngkarst,
            &mut near,
            std::slice::from_ref(&alone),
            &Mode::Init(Vec::new()),
            false,
        )
        .unwrap();
        assert_eq!(summary.tally.waiting, 1);
        assert!(forge.tracking().proposals[0].text.contains("entrance 56 m"));

        // Two clues: the entrance and the name of the folder.
        let both = project("zone/bournillon/thconfig", &["plan"]);
        let forge = Forges::default();
        let summary = pass_with(
            &forge,
            &ngkarst,
            &mut near,
            &[both],
            &Mode::Init(Vec::new()),
            false,
        )
        .unwrap();
        assert_eq!(summary.tally.linked, 1, "{:?}", summary.lines);

        // Therion fails: the other clues still work, and the row says it.
        let forge = Forges::default();
        let mut broken = Failing(Vec::new(), true);
        let summary = pass_with(
            &forge,
            &ngkarst,
            &mut broken,
            &[alone],
            &Mode::Init(Vec::new()),
            false,
        )
        .unwrap();
        assert!(
            summary
                .lines
                .iter()
                .any(|line| line.contains("Therion fails: therion not found"))
        );
        assert_eq!(forge.tracking().links[0].last_run, "therion fails");
    }

    /// A source whose project has no coordinate system.
    struct Unplaced;

    impl EntranceSource for Unplaced {
        fn entrances(&mut self, _: &ProjectInfo) -> Result<Vec<Position>, NoEntrances> {
            Err(NoEntrances::NotGeoreferenced)
        }
    }

    #[test]
    fn a_project_without_a_coordinate_system_is_no_failure() {
        // Two clues, the folder and the export: the link does not need the entrances.
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
        let forge = Forges::default();
        let summary = pass_with(
            &forge,
            &ngkarst,
            &mut Unplaced,
            &[project(P9_CONFIG, &["martel-p9"])],
            &Mode::Init(Vec::new()),
            false,
        )
        .unwrap();
        assert_eq!(summary.tally.linked, 1, "{:?}", summary.lines);
        assert!(summary.lines.iter().any(|line| {
            line == &format!("{P9_CONFIG}: no entrance: the project is not georeferenced")
        }));
        assert!(
            !summary
                .lines
                .iter()
                .any(|line| line.contains(": Therion fails"))
        );

        // With one clue only, the row waits as for any project, and it does not say that Therion
        // failed.
        let forge = Forges::default();
        let summary = pass_with(
            &forge,
            &ngkarst,
            &mut Unplaced,
            &[project("zone/p9/thconfig", &["plan"])],
            &Mode::Init(Vec::new()),
            false,
        )
        .unwrap();
        assert_eq!(summary.tally.waiting, 1, "{:?}", summary.lines);
        assert_ne!(forge.tracking().links[0].last_run, "therion fails");

        // A failure of Therion keeps the old rule: two clues do not link, the row says why.
        let forge = Forges::default();
        let mut broken = Failing(Vec::new(), true);
        let summary = pass_with(
            &forge,
            &ngkarst,
            &mut broken,
            &[project(P9_CONFIG, &["martel-p9"])],
            &Mode::Init(Vec::new()),
            false,
        )
        .unwrap();
        assert_eq!((summary.tally.linked, summary.tally.therion_fails), (0, 1));
        assert_eq!(forge.tracking().links[0].last_run, "therion fails");
    }

    #[test]
    fn init_keeps_the_rows_that_left_so_that_update_deletes_their_folder() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, &format!("ok {P9}"))], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let summary = pass(&forge, &ngkarst, &[], &Mode::Init(Vec::new()), false);
        assert_eq!(summary.errors, 0);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert_eq!(forge.tracking().links[0].last_run, format!("ok {P9}"));
        let other = [project(Z1_CONFIG, &[])];
        let summary = pass(&forge, &ngkarst, &other, &update(), false);
        assert_eq!(summary.errors, 0);
        assert_eq!(ngkarst.writes(), ["delete f0"]);
        assert_eq!(forge.tracking().links[0].last_run, "absent");
    }

    #[test]
    fn a_decided_again_row_keeps_the_ticked_boxes_of_the_same_proposals() {
        let mut tracking = Tracking::default();
        for (accepted, text) in [(true, "cavity A"), (false, "cavity B")] {
            tracking.proposals.push(Proposal {
                accepted,
                thconfig: P9_CONFIG.to_owned(),
                text: text.to_owned(),
            });
        }
        let edit = Edit::SetProposals {
            thconfig: P9_CONFIG.to_owned(),
            texts: vec!["cavity A".to_owned(), "cavity C".to_owned()],
        };
        apply_edits(&mut tracking, vec![edit]);
        let boxes: Vec<_> = tracking
            .proposals
            .iter()
            .map(|proposal| (proposal.accepted, proposal.text.as_str()))
            .collect();
        assert_eq!(boxes, [(true, "cavity A"), (false, "cavity C")]);
    }

    #[test]
    fn update_that_finds_no_project_deletes_nothing() {
        // A wrong or incomplete checkout: every row looks gone, and no folder may go.
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, &format!("ok {P9}"))], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let summary = pass(&forge, &ngkarst, &[], &update(), false);
        assert_eq!(summary.errors, 1, "{:?}", summary.lines);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert_ne!(forge.tracking().last_commit.as_deref(), Some(HEAD));
    }

    #[test]
    fn init_leaves_the_target_of_a_rename_to_update() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, &format!("ok {P9}"))], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let new = "zone-5/martel-p9/cavite.thconfig";
        let renames = vec![(P9_CONFIG.to_owned(), new.to_owned())];
        let summary = pass(
            &forge,
            &ngkarst,
            &[project(new, &["martel-p9"])],
            &Mode::Init(renames.clone()),
            false,
        );
        assert_eq!(summary.errors, 0);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        let tracking = forge.tracking();
        assert_eq!(tracking.links.len(), 1);
        assert_eq!(tracking.links[0].thconfig, P9_CONFIG);
        assert_eq!(tracking.links[0].last_run, format!("ok {P9}"));
        // Then `link-update` follows the rename.
        let mode = Mode::Update(UpdateOptions {
            all: false,
            renames,
            changed: vec![new.to_owned()],
            no_history: false,
        });
        let summary = pass(
            &forge,
            &ngkarst,
            &[project(new, &["martel-p9"])],
            &mode,
            false,
        );
        assert_eq!(summary.errors, 0, "{:?}", summary.lines);
        assert_eq!(ngkarst.writes(), [format!("reference f0 {REPO}#{new}")]);
        assert_eq!(forge.tracking().links[0].thconfig, new);
    }

    #[test]
    fn a_file_that_is_no_project_any_more_keeps_its_folder() {
        let forge = Forges::with_rows(&[(EXISTING, Some(P9), false, &format!("ok {P9}"))], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(EXISTING, P9);
        let summary = pass(&forge, &ngkarst, &[], &update(), false);
        assert_eq!(summary.errors, 0);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert_eq!(forge.tracking().links[0].last_run, "not a project");
    }

    #[test]
    fn a_cleared_cavity_deletes_the_old_folder_and_decides_again() {
        let forge = Forges::with_rows(&[(P9_CONFIG, None, false, &format!("ok {P9}"))], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let summary = pass(
            &forge,
            &ngkarst,
            &[project(P9_CONFIG, &["martel-p9"])],
            &update(),
            false,
        );
        assert_eq!(summary.errors, 0, "{:?}", summary.lines);
        let writes = ngkarst.writes();
        assert_eq!(writes[0], "delete f0");
        assert!(writes[1].starts_with("create"), "{writes:?}");
    }

    #[test]
    fn init_leaves_a_cleared_cavity_to_update_so_that_the_old_folder_goes() {
        let forge = Forges::with_rows(&[(P9_CONFIG, None, false, &format!("ok {P9}"))], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let projects = [project(P9_CONFIG, &["martel-p9"])];
        pass(&forge, &ngkarst, &projects, &Mode::Init(Vec::new()), false);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert_eq!(forge.tracking().links[0].last_run, format!("ok {P9}"));
    }

    #[test]
    fn a_failure_of_ngkarst_leaves_the_error_in_the_row_and_the_next_pass_tries_again() {
        for call in ["create_folder", "find_folders"] {
            let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, "waiting")], &[]);
            let projects = [project(P9_CONFIG, &["martel-p9"])];
            let down = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).failing(call);
            let summary = pass(&forge, &down, &projects, &update(), false);
            assert_eq!(summary.errors, 1, "{call}: {:?}", summary.lines);
            assert!(
                forge.tracking().links[0].last_run.starts_with("error:"),
                "{call}"
            );
            assert_ne!(forge.tracking().last_commit.as_deref(), Some(HEAD));
            let up = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
            let summary = pass(&forge, &up, &projects, &update(), false);
            assert_eq!(summary.errors, 0, "{call}: {:?}", summary.lines);
            assert_eq!(forge.tracking().links[0].last_run, format!("ok {P9}"));
        }
    }

    #[test]
    fn a_move_that_fails_keeps_the_old_state_and_is_tried_again() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(Z1), false, &format!("ok {P9}"))], &[]);
        let projects = [project(P9_CONFIG, &["martel-p9"])];
        let cavities = [(P9, "Gouffre Martel P9"), (Z1, "Z1")];
        let down = Memory::with_cavities(&cavities)
            .folder(P9_CONFIG, P9)
            .failing("move_folder");
        let summary = pass(&forge, &down, &projects, &update(), false);
        assert_eq!(summary.errors, 1, "{:?}", summary.lines);
        assert!(forge.tracking().links[0].last_run.starts_with("error:"));
        let up = Memory::with_cavities(&cavities).folder(P9_CONFIG, P9);
        let summary = pass(&forge, &up, &projects, &update(), false);
        assert_eq!(summary.errors, 0, "{:?}", summary.lines);
        assert_eq!(up.writes(), [format!("move f0 {Z1}")]);
    }

    #[test]
    fn update_without_a_processed_commit_deletes_no_folder() {
        // A rename looks like a deletion when no commit gives the history.
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, &format!("ok {P9}"))], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let mode = Mode::Update(UpdateOptions {
            all: true,
            no_history: true,
            ..UpdateOptions::default()
        });
        let moved = "zone-5/martel-p9/cavite.thconfig";
        let summary = pass(
            &forge,
            &ngkarst,
            &[project(moved, &["martel-p9"])],
            &mode,
            false,
        );
        assert!(summary.errors >= 1, "{:?}", summary.lines);
        assert!(
            ngkarst
                .writes()
                .iter()
                .all(|call| !call.starts_with("delete")),
            "{:?}",
            ngkarst.writes()
        );
    }

    #[test]
    fn init_after_a_failed_rename_leaves_the_target_to_update() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, &format!("ok {P9}"))], &[]);
        let new = "zone-5/martel-p9/cavite.thconfig";
        let mode = Mode::Update(UpdateOptions {
            all: false,
            renames: vec![(P9_CONFIG.to_owned(), new.to_owned())],
            changed: vec![new.to_owned()],
            no_history: false,
        });
        let down = Memory::with_cavities(&[(P9, "Gouffre Martel P9")])
            .folder(P9_CONFIG, P9)
            .failing("set_folder_reference");
        pass(&forge, &down, &[project(new, &["martel-p9"])], &mode, false);
        let ok = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]).folder(P9_CONFIG, P9);
        let init = Mode::Init(vec![(P9_CONFIG.to_owned(), new.to_owned())]);
        pass(&forge, &ok, &[project(new, &["martel-p9"])], &init, false);
        assert_eq!(ok.writes(), Vec::<String>::new());
        let summary = pass(&forge, &ok, &[project(new, &["martel-p9"])], &mode, false);
        assert_eq!(summary.errors, 0, "{:?}", summary.lines);
        assert_eq!(ok.writes(), [format!("reference f0 {REPO}#{new}")]);
    }

    #[test]
    fn a_failure_of_therion_never_links() {
        let forge = Forges::default();
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
        let mut broken = Failing(Vec::new(), true);
        let sure = project(P9_CONFIG, &["martel-p9"]);
        let summary = pass_with(
            &forge,
            &ngkarst,
            &mut broken,
            &[sure],
            &Mode::Init(Vec::new()),
            false,
        )
        .unwrap();
        assert_eq!(summary.tally.linked, 0);
        assert_eq!(summary.tally.therion_fails, 1);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert_eq!(forge.tracking().links[0].last_run, "therion fails");
        assert_eq!(forge.tracking().proposals.len(), 1);

        // Once Therion works again, the next pass decides the row again and links it.
        let summary = pass(
            &forge,
            &ngkarst,
            &[project(P9_CONFIG, &["martel-p9"])],
            &Mode::Init(Vec::new()),
            false,
        );
        assert_eq!(summary.tally.linked, 1, "{:?}", summary.lines);
        assert_eq!(forge.tracking().proposals.len(), 0);
    }

    /// The table of the run of the ticket #25: 26 projects, 17 of them linked.
    #[test]
    fn each_project_counts_once_and_each_project_without_a_link_is_named() {
        let ok = format!("ok {P9}");
        let mut rows: Vec<(String, Option<&str>, &str)> = (0..17)
            .map(|index| (format!("linked/{index}/thconfig"), Some(P9), ok.as_str()))
            .collect();
        for (state, count) in [
            ("waiting", 4),
            ("no candidate", 2),
            ("no export", 1),
            ("therion fails", 2),
        ] {
            for index in 0..count {
                rows.push((format!("{state}/{index}/thconfig"), None, state));
            }
        }
        let table: Vec<_> = rows
            .iter()
            .map(|(path, cavity, state)| (path.as_str(), *cavity, false, *state))
            .collect();
        let proposals = ["waiting/0/thconfig", "waiting/0/thconfig"];
        let forge = Forges::with_rows(&table, &proposals);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
        let projects: Vec<ProjectInfo> = rows
            .iter()
            .map(|(path, _, state)| {
                let exports: &[&str] = if *state == "no export" {
                    &[]
                } else {
                    &["plan"]
                };
                project(path, exports)
            })
            .collect();
        let summary = pass(&forge, &ngkarst, &projects, &update(), false);
        let report = summary.lines.join("\n");
        for line in [
            "waiting/0/thconfig: waiting for a human, 2 proposals in the tracking issue",
            "waiting/1/thconfig: waiting for a decision of link-init",
            "no candidate/1/thconfig: no candidate",
            "no export/0/thconfig: no export",
            "therion fails/1/thconfig: Therion failed at the last decision",
            "26 projects: 17 linked, 0 not published, 4 waiting for a human, 2 no candidate, \
             1 no export, 2 Therion fails, 0 in error",
            "tracking issue #1: updated",
        ] {
            assert!(summary.lines.iter().any(|l| l == line), "{line}\n{report}");
        }
        // 9 projects without a link, the counts, the issue: a linked project has no line.
        assert_eq!(summary.lines.len(), 11, "{report}");
    }

    #[test]
    fn an_action_is_told_once_done_with_its_folder_and_its_cavity() {
        let forge = Forges::with_rows(&[(P9_CONFIG, Some(P9), false, "waiting")], &[]);
        let projects = [project(P9_CONFIG, &["martel-p9"])];
        let cavities = [(P9, "Gouffre Martel P9"), (Z1, "Z1")];
        let down = Memory::with_cavities(&cavities).failing("create_folder");
        let report = pass(&forge, &down, &projects, &update(), false)
            .lines
            .join("\n");
        assert!(!report.contains("created"), "{report}");
        assert!(report.contains("1 in error"), "{report}");

        let up = Memory::with_cavities(&cavities);
        let summary = pass(&forge, &up, &projects, &update(), false);
        assert_eq!(
            summary.lines[0],
            format!(
                "{P9_CONFIG}: created the folder `P9/cavite.thconfig` (f0) on the cavity \
                 Gouffre Martel P9 ({P9})"
            )
        );

        let forge = Forges::with_rows(&[(P9_CONFIG, Some(Z1), false, &format!("ok {P9}"))], &[]);
        let summary = pass(&forge, &up, &projects, &update(), false);
        assert_eq!(
            summary.lines[0],
            format!(
                "{P9_CONFIG}: moved the folder `P9/cavite.thconfig` (f0) on the cavity Gouffre \
                 Martel P9 ({P9}) to the cavity Z1 ({Z1})"
            )
        );
    }

    #[test]
    fn init_counts_apart_the_rows_that_it_leaves_to_update() {
        let forge = Forges::with_rows(
            &[
                (P9_CONFIG, Some(P9), false, "waiting"),
                (Z1_CONFIG, Some(Z1), false, &format!("ok {Z1}")),
            ],
            &[],
        );
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9"), (Z1, "Z1")]);
        let projects = [project(P9_CONFIG, &["p"]), project(Z1_CONFIG, &["z"])];
        let summary = pass(&forge, &ngkarst, &projects, &Mode::Init(Vec::new()), false);
        assert_eq!((summary.tally.linked, summary.tally.left), (1, 1));
        assert_eq!(
            summary.lines[0],
            format!("{P9_CONFIG}: left to link-update")
        );
    }

    /// A source that counts its runs of Therion.
    struct Counted(Result<Vec<Position>, NoEntrances>, usize);

    impl EntranceSource for Counted {
        fn entrances(&mut self, _: &ProjectInfo) -> Result<Vec<Position>, NoEntrances> {
            self.1 += 1;
            self.0.clone()
        }
    }

    const NEAR: Position = Position {
        latitude: 45.0,
        longitude: 6.0,
    };

    /// `link-update` on a link that a human wrote to the cavity `Z1`, whose entrance is at `NEAR`:
    /// the warnings, and the number of runs of Therion.
    fn warnings(
        thconfig: &str,
        last_run: &str,
        source: Result<Vec<Position>, NoEntrances>,
        mode: &Mode,
    ) -> (Vec<String>, usize) {
        let forge = Forges::with_rows(&[(thconfig, Some(Z1), false, last_run)], &[]);
        let mut ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9"), (Z1, "GSF3")]);
        ngkarst.entrances.push(Entrance {
            uuid: "e1".to_owned(),
            name: None,
            cavity: Some(thkit_ngkarst::CavityRef {
                uuid: Z1.to_owned(),
                name: "GSF3".to_owned(),
            }),
            position: Some(NEAR),
        });
        let mut source = Counted(source, 0);
        let projects = [project(thconfig, &["plan"])];
        let summary = pass_with(&forge, &ngkarst, &mut source, &projects, mode, false).unwrap();
        // The warning never stops the link.
        assert_eq!(summary.errors, 0, "{:?}", summary.lines);
        assert_eq!(forge.tracking().links[0].last_run, format!("ok {Z1}"));
        let found = summary
            .lines
            .into_iter()
            .filter(|line| line.contains("warning: no clue supports"))
            .collect();
        (found, source.1)
    }

    #[test]
    fn a_link_that_no_clue_supports_gets_a_warning() {
        let far = Position {
            latitude: 45.1,
            longitude: 6.0,
        };
        for (source, detail) in [
            (Ok(Vec::new()), "the project declares no entrance"),
            (Ok(vec![far]), "no entrance within 100 m"),
            (
                Err(NoEntrances::NotGeoreferenced),
                "the project is not georeferenced",
            ),
            (
                Err(NoEntrances::Failed("log\nerror: no file".to_owned())),
                "Therion fails: error: no file",
            ),
        ] {
            let (found, runs) = warnings("zone/A1/thconfig", "no candidate", source, &update());
            assert_eq!((found.len(), runs), (1, 1), "{found:?}");
            assert!(
                found[0].starts_with("zone/A1/thconfig: warning:"),
                "{found:?}"
            );
            assert!(found[0].contains(&format!("GSF3 ({Z1})")), "{found:?}");
            assert!(found[0].contains(detail), "{found:?}");
        }
    }

    #[test]
    fn a_link_that_a_clue_supports_gets_no_warning() {
        // The names agree: Therion does not run.
        let (found, runs) = warnings("zone/GSF3/thconfig", "waiting", Ok(Vec::new()), &update());
        assert_eq!((found.len(), runs), (0, 0), "{found:?}");
        // The entrance is at the place of the one of ngkarst.
        let (found, runs) = warnings("zone/A1/thconfig", "waiting", Ok(vec![NEAR]), &update());
        assert_eq!((found.len(), runs), (0, 1), "{found:?}");
    }

    #[test]
    fn a_link_in_line_is_not_checked_again() {
        let all = Mode::Update(UpdateOptions {
            all: true,
            ..UpdateOptions::default()
        });
        for mode in [update(), all] {
            let ok = format!("ok {Z1}");
            let (found, runs) = warnings("zone/A1/thconfig", &ok, Ok(Vec::new()), &mode);
            assert_eq!((found.len(), runs), (0, 0), "{found:?}");
        }
    }

    /// A project whose `thconfig` declares these cavities (rule L-11b).
    fn declaring(thconfig: &str, exports: &[&str], declared: &[&str]) -> ProjectInfo {
        ProjectInfo {
            declared: declared.iter().map(|uuid| (*uuid).to_owned()).collect(),
            ..project(thconfig, exports)
        }
    }

    #[test]
    fn a_known_declared_cavity_links_against_the_clues_and_without_therion() {
        let forge = Forges::default();
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9"), (Z1, "Gouffre Z1")])
            .failing("entrances");
        // The directory and the export point to Z1, and Therion fails: the declaration wins.
        let mut broken = Failing(Vec::new(), true);
        let summary = pass_with(
            &forge,
            &ngkarst,
            &mut broken,
            &[declaring(Z1_CONFIG, &["z1"], &[P9])],
            &Mode::Init(Vec::new()),
            false,
        )
        .unwrap();
        assert_eq!(summary.errors, 0, "{:?}", summary.lines);
        assert_eq!(summary.tally.linked, 1);
        assert!(
            summary.lines.contains(&format!(
                "{Z1_CONFIG}: link to Gouffre Martel P9 ({P9}): declaration in the thconfig"
            )),
            "{:?}",
            summary.lines
        );
        assert_eq!(
            ngkarst.writes(),
            [format!("create {P9} Z1/thconfig {REPO}#{Z1_CONFIG}")]
        );
        let tracking = forge.tracking();
        assert_eq!(tracking.links[0].cavity.as_ref().unwrap().uuid, P9);
        assert_eq!(tracking.links[0].last_run, format!("ok {P9}"));
        assert_eq!(tracking.proposals, []);
    }

    #[test]
    fn update_links_a_new_thconfig_that_declares_its_cavity() {
        let forge = Forges::with_rows(&[], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
        let summary = pass(
            &forge,
            &ngkarst,
            &[declaring("zone/neuve/thconfig", &["neuve"], &[P9])],
            &update(),
            false,
        );
        assert_eq!(summary.tally.linked, 1, "{:?}", summary.lines);
        assert_eq!(
            ngkarst.writes(),
            [format!(
                "create {P9} neuve/thconfig {REPO}#zone/neuve/thconfig"
            )]
        );
    }

    #[test]
    fn an_unknown_declared_cavity_never_links_and_says_why() {
        let forge = Forges::default();
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
        // Without the declaration, the directory and the export would link P9.
        let summary = pass(
            &forge,
            &ngkarst,
            &[declaring(P9_CONFIG, &["martel-p9"], &[Z1])],
            &Mode::Init(Vec::new()),
            false,
        );
        assert_eq!(summary.errors, 0);
        assert_eq!(summary.tally.waiting, 1);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert!(
            summary.lines.contains(&format!(
                "{P9_CONFIG}: no link: the declared cavity {Z1} is not in ngkarst"
            )),
            "{:?}",
            summary.lines
        );
        let tracking = forge.tracking();
        assert!(tracking.links[0].cavity.is_none());
        assert_eq!(tracking.links[0].last_run, "waiting");
        let texts: Vec<&str> = tracking
            .proposals
            .iter()
            .map(|proposal| proposal.text.as_str())
            .collect();
        assert_eq!(
            texts,
            [
                format!(" → {Z1} (not in ngkarst) — declaration in the thconfig"),
                format!(" → {P9} (Gouffre Martel P9) — directory « P9 », export « martel-p9 »"),
            ]
        );
    }

    #[test]
    fn an_unknown_declared_cavity_without_any_clue_is_still_a_proposal() {
        let forge = Forges::default();
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
        let summary = pass(
            &forge,
            &ngkarst,
            &[declaring("zone/xyz/thconfig", &["xyz"], &[Z1])],
            &Mode::Init(Vec::new()),
            false,
        );
        assert_eq!(summary.tally.waiting, 1);
        assert_eq!(summary.tally.no_candidate, 0);
        assert_eq!(forge.tracking().proposals.len(), 1);
    }

    #[test]
    fn two_declared_cavities_never_link() {
        let forge = Forges::default();
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9"), (Z1, "Gouffre Z1")]);
        let summary = pass(
            &forge,
            &ngkarst,
            &[declaring(P9_CONFIG, &["martel-p9"], &[P9, Z1])],
            &Mode::Init(Vec::new()),
            false,
        );
        assert_eq!(summary.tally.waiting, 1);
        assert_eq!(ngkarst.writes(), Vec::<String>::new());
        assert!(
            summary.lines.contains(&format!(
                "{P9_CONFIG}: no link: the thconfig declares 2 cavities: {P9}, {Z1}"
            )),
            "{:?}",
            summary.lines
        );
        let texts: Vec<String> = forge
            .tracking()
            .proposals
            .iter()
            .map(|proposal| proposal.text.clone())
            .collect();
        assert_eq!(
            texts,
            [
                format!(
                    " → {P9} (Gouffre Martel P9) — directory « P9 », export « martel-p9 », \
                     declaration in the thconfig, one of 2 cavities declared"
                ),
                format!(
                    " → {Z1} (Gouffre Z1) — declaration in the thconfig, one of 2 cavities \
                     declared"
                ),
            ]
        );
    }

    #[test]
    fn a_declaration_never_changes_what_a_human_decided() {
        let forge = Forges::with_rows(
            &[
                (P9_CONFIG, Some(Z1), false, &format!("ok {Z1}")),
                (Z1_CONFIG, None, true, "not published"),
            ],
            &[],
        );
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9"), (Z1, "Gouffre Z1")])
            .folder(P9_CONFIG, Z1);
        let projects = [
            declaring(P9_CONFIG, &["martel-p9"], &[P9]),
            declaring(Z1_CONFIG, &["z1"], &[P9]),
        ];
        for mode in [
            Mode::Init(Vec::new()),
            Mode::Update(UpdateOptions {
                all: true,
                ..UpdateOptions::default()
            }),
        ] {
            let summary = pass(&forge, &ngkarst, &projects, &mode, false);
            assert_eq!(summary.errors, 0, "{:?}", summary.lines);
            assert_eq!(ngkarst.writes(), Vec::<String>::new());
            let tracking = forge.tracking();
            assert_eq!(tracking.links[0].cavity.as_ref().unwrap().uuid, Z1);
            assert!(tracking.links[1].cavity.is_none());
            assert!(tracking.links[1].do_not_publish);
        }
    }

    #[test]
    fn a_link_that_the_declaration_supports_gets_no_warning() {
        let forge = Forges::with_rows(&[("zone/x/thconfig", Some(P9), false, "waiting")], &[]);
        let ngkarst = Memory::with_cavities(&[(P9, "Gouffre Martel P9")]);
        let summary = pass(
            &forge,
            &ngkarst,
            &[declaring("zone/x/thconfig", &["x"], &[P9])],
            &update(),
            false,
        );
        assert!(
            !summary.lines.iter().any(|line| line.contains("warning")),
            "{:?}",
            summary.lines
        );
    }
}
