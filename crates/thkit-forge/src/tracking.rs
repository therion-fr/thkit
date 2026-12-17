//! The tracking issue of a survey repository (rules S-27 to S-34).
//!
//! Its description is the source of truth of the links between the projects of the repository
//! and the cavities of ngkarst. A human edits it in the forge; thkit reads it, keeps the cells
//! and boxes that the human sets, and rewrites the rest.

use crate::{Error, Forge, Issue};

/// Marker that identifies the tracking issue (rule S-27).
pub const MARKER: &str = "<!-- thkit:tracking-issue v1 -->";

/// Language of the tracking issue (rule S-27).
///
/// The language is the one of the labels that the human reads: title, introduction, headings,
/// header of the table and lines of the state. The states of the column of the last run are
/// machine words and stay the same in every language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// French, the default.
    #[default]
    Fr,
    /// English.
    En,
}

impl Language {
    /// Every language, in the order of the detection.
    const ALL: [Self; 2] = [Self::Fr, Self::En];

    /// Title of the tracking issue.
    #[must_use]
    pub const fn title(self) -> &'static str {
        self.labels().title
    }

    const fn labels(self) -> &'static Labels {
        match self {
            Self::Fr => &FRENCH,
            Self::En => &ENGLISH,
        }
    }
}

impl std::str::FromStr for Language {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "fr" => Ok(Self::Fr),
            "en" => Ok(Self::En),
            _ => Err(format!("unknown language `{text}`: expected `fr` or `en`")),
        }
    }
}

/// The labels of the description in one language.
struct Labels {
    title: &'static str,
    introduction: &'static str,
    links: &'static str,
    proposals: &'static str,
    state: &'static str,
    table_header: [&'static str; 4],
    last_commit: &'static str,
    last_published: &'static str,
    /// Value of the last commit when no commit was processed.
    none: &'static str,
}

const FRENCH: Labels = Labels {
    title: "thkit : liens entre projets Therion et ngkarst",
    introduction: "Thkit tient cette issue. Modifiez les colonnes Cavité et Ne pas publier : \
thkit garde ces modifications.\nPour accepter une proposition, écrivez sa cavité dans la colonne \
Cavité. thkit réécrit le reste de cette description.",
    links: "## Liens",
    proposals: "## Propositions",
    state: "## État",
    table_header: ["thconfig", "Cavité", "Ne pas publier", "Dernier passage"],
    last_commit: "Dernier commit traité :",
    last_published: "Dernier commit publié :",
    none: "aucun",
};

const ENGLISH: Labels = Labels {
    title: "thkit: links between Therion projects and ngkarst",
    introduction: "This issue is kept by thkit. Edit the Cavity and Do not publish \
columns: thkit keeps these edits.\nTo accept a proposal, write its cavity in the Cavity column. \
thkit rewrites the rest of this description.",
    links: "## Links",
    proposals: "## Proposals",
    state: "## State",
    table_header: ["thconfig", "Cavity", "Do not publish", "Last run"],
    last_commit: "Last processed commit:",
    last_published: "Last published commit:",
    none: "none",
};

/// `Last run` of a link whose project no longer exists (rule S-33).
pub const ABSENT: &str = "absent";

/// A cavity of ngkarst, as the human wrote it: a uuid, or the address of the cavity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CavityRef {
    /// Text of the cell.
    pub text: String,
    /// Identifier of the cavity.
    pub uuid: String,
}

impl CavityRef {
    /// Reads a cell (rule S-29): a uuid, or an address that ends with `/cavites/<uuid>`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let uuid = if is_uuid(text) {
            text
        } else if text.starts_with("https://") || text.starts_with("http://") {
            let path = text.trim_end_matches('/');
            let (head, uuid) = path.rsplit_once('/')?;
            if !head.ends_with("/cavites") || !is_uuid(uuid) {
                return None;
            }
            uuid
        } else {
            return None;
        };
        Some(Self {
            text: text.to_owned(),
            uuid: uuid.to_ascii_lowercase(),
        })
    }
}

fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups.iter().zip([8, 4, 4, 4, 12]).all(|(group, length)| {
            group.len() == length && group.chars().all(|character| character.is_ascii_hexdigit())
        })
}

/// One row of the table of links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Path of the `thconfig`, relative to the root of the repository, with `/`.
    pub thconfig: String,
    /// Cavity of ngkarst, if a human or a proposal set it.
    pub cavity: Option<CavityRef>,
    /// `true` if the outputs of the project must not be published.
    pub do_not_publish: bool,
    /// State of the last run, written by thkit.
    pub last_run: String,
}

/// A proposal that waits for a human (rule S-30).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// `true` if the box is ticked.
    pub accepted: bool,
    /// Path of the `thconfig` that the proposal is about.
    pub thconfig: String,
    /// The text after the path, as written.
    pub text: String,
}

/// Content of the tracking issue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tracking {
    /// Language of the description: read by [`Tracking::parse`], kept by [`Tracking::render`].
    pub language: Language,
    /// Links, sorted by path.
    pub links: Vec<Link>,
    /// Proposals, in the order of the issue.
    pub proposals: Vec<Proposal>,
    /// SHA of the last commit processed.
    pub last_commit: Option<String>,
    /// SHA of the last commit published by `therion-update` (rule P-17). The line is optional:
    /// `link-update` moves `last_commit`, and the two commands must not hide each other's
    /// changes.
    pub last_published: Option<String>,
}

/// A line of the description that does not follow the format (rule S-32).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("tracking issue, line {line}: {reason}: `{text}`")]
pub struct FormatError {
    /// Number of the line, from 1.
    pub line: usize,
    /// Text of the line.
    pub text: String,
    /// What is wrong.
    pub reason: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Introduction,
    Links,
    Proposals,
    State,
}

impl Tracking {
    /// Reads a description (rules S-28 to S-32).
    ///
    /// # Errors
    ///
    /// [`FormatError`] on the first line that does not follow the format.
    pub fn parse(body: &str) -> Result<Self, FormatError> {
        let lines: Vec<&str> = body.lines().collect();
        let error = |index: usize, reason: &str| FormatError {
            line: index + 1,
            text: lines
                .get(index)
                .map_or_else(String::new, |line| (*line).to_owned()),
            reason: reason.to_owned(),
        };
        let start = lines
            .iter()
            .position(|line| line.contains(MARKER))
            .ok_or_else(|| error(0, "the marker of the tracking issue is missing"))?;
        let language = detect_language(&lines[start + 1..]);
        let mut reader = Reader::new(language);
        for (index, raw) in lines.iter().enumerate().skip(start + 1) {
            reader
                .line(raw.trim())
                .map_err(|reason| error(index, reason))?;
        }
        if reader.seen.len() != 3 {
            return Err(error(
                lines.len().saturating_sub(1),
                "the sections Links, Proposals and State are expected",
            ));
        }
        if !reader.commit_line {
            return Err(error(
                lines.len().saturating_sub(1),
                "`Last processed commit:` is expected in the section State",
            ));
        }
        if reader.table_lines < 2 {
            return Err(error(start, "the table of links has no header"));
        }
        let mut tracking = reader.tracking;
        tracking.language = language;
        tracking
            .links
            .sort_by(|left, right| left.thconfig.cmp(&right.thconfig));
        Ok(tracking)
    }

    /// Writes the description (rule S-28).
    #[must_use]
    pub fn render(&self) -> String {
        let labels = self.language.labels();
        let mut lines = vec![
            MARKER.to_owned(),
            labels.introduction.to_owned(),
            String::new(),
            labels.links.to_owned(),
            String::new(),
            format!("| {} |", labels.table_header.join(" | ")),
            "|---|---|---|---|".to_owned(),
        ];
        lines.extend(self.links.iter().map(|link| {
            format!(
                "| `{}` | {} | {} | {} |",
                link.thconfig,
                link.cavity
                    .as_ref()
                    .map_or("", |cavity| cavity.text.as_str()),
                if link.do_not_publish { "[x]" } else { "[ ]" },
                link.last_run.replace('|', "/").replace(['\n', '\r'], " ")
            )
        }));
        lines.extend([String::new(), labels.proposals.to_owned(), String::new()]);
        lines.extend(self.proposals.iter().map(|proposal| {
            format!(
                "- [{}] `{}`{}",
                if proposal.accepted { "x" } else { " " },
                proposal.thconfig,
                proposal.text
            )
        }));
        if !self.proposals.is_empty() {
            lines.push(String::new());
        }
        let commit = self
            .last_commit
            .as_ref()
            .map_or_else(|| labels.none.to_owned(), |sha| format!("`{sha}`"));
        lines.extend([
            labels.state.to_owned(),
            String::new(),
            format!("{} {commit}", labels.last_commit),
        ]);
        if let Some(sha) = &self.last_published {
            lines.push(format!("{} `{sha}`", labels.last_published));
        }
        let mut text = lines.join("\n");
        text.push('\n');
        text
    }

    /// Merges the projects found by a run into the table (rule S-33). `found` gives, for each
    /// project, the path of its `thconfig` and the state of the run.
    pub fn merge(&mut self, found: &[(String, String)]) {
        for link in &mut self.links {
            if !found.iter().any(|(thconfig, _)| *thconfig == link.thconfig) {
                ABSENT.clone_into(&mut link.last_run);
            }
        }
        for (thconfig, state) in found {
            match self
                .links
                .iter_mut()
                .find(|link| link.thconfig == *thconfig)
            {
                Some(link) => link.last_run.clone_from(state),
                None => self.links.push(Link {
                    thconfig: thconfig.clone(),
                    cavity: None,
                    do_not_publish: false,
                    last_run: state.clone(),
                }),
            }
        }
        self.links
            .sort_by(|left, right| left.thconfig.cmp(&right.thconfig));
    }
}

/// State of [`Tracking::parse`] between two lines.
struct Reader {
    labels: &'static Labels,
    tracking: Tracking,
    section: Section,
    seen: Vec<Section>,
    table_lines: usize,
    /// `true` once the line `Last processed commit:` is read (rule S-31).
    commit_line: bool,
}

impl Reader {
    fn new(language: Language) -> Self {
        Self {
            labels: language.labels(),
            tracking: Tracking::default(),
            section: Section::Introduction,
            seen: Vec::new(),
            table_lines: 0,
            commit_line: false,
        }
    }

    /// Reads one trimmed line after the marker.
    fn line(&mut self, text: &str) -> Result<(), &'static str> {
        if text.starts_with("## ") {
            let next = match text {
                _ if text == self.labels.links => Section::Links,
                _ if text == self.labels.proposals => Section::Proposals,
                _ if text == self.labels.state => Section::State,
                _ => return Err("unknown section"),
            };
            let expected = [Section::Links, Section::Proposals, Section::State];
            if expected.get(self.seen.len()) != Some(&next) {
                return Err("the sections must be Links, Proposals, State, once each");
            }
            self.seen.push(next);
            self.section = next;
            return Ok(());
        }
        if text.is_empty() {
            return Ok(());
        }
        match self.section {
            Section::Introduction => Ok(()),
            Section::Links => self.table_line(text),
            Section::Proposals => {
                self.tracking.proposals.push(parse_proposal(text)?);
                Ok(())
            }
            Section::State if text.starts_with(self.labels.last_published) => {
                let sha = code_span(text[self.labels.last_published.len()..].trim())
                    .filter(|sha| sha.chars().all(|character| character.is_ascii_hexdigit()))
                    .ok_or("a commit SHA in a code span is expected")?;
                self.tracking.last_published = Some(sha.to_owned());
                Ok(())
            }
            Section::State => {
                let value = text
                    .strip_prefix(self.labels.last_commit)
                    .map(str::trim)
                    .ok_or("`Last processed commit:` is expected")?;
                self.commit_line = true;
                self.tracking.last_commit = match value {
                    _ if value == self.labels.none => None,
                    _ => Some(
                        code_span(value)
                            .filter(|sha| {
                                sha.chars().all(|character| character.is_ascii_hexdigit())
                            })
                            .ok_or("a commit SHA in a code span is expected")?
                            .to_owned(),
                    ),
                };
                Ok(())
            }
        }
    }

    fn table_line(&mut self, text: &str) -> Result<(), &'static str> {
        let cells = table_cells(text).ok_or("a table row is expected")?;
        match self.table_lines {
            0 if cells == self.labels.table_header => {}
            0 => return Err("the header of the table is not the expected one"),
            1 if cells.len() == 4 && cells.iter().all(|cell| is_separator(cell)) => {}
            1 => return Err("the separator of the table is expected"),
            _ => {
                let link = parse_link(&cells)?;
                if self
                    .tracking
                    .links
                    .iter()
                    .any(|known| known.thconfig == link.thconfig)
                {
                    return Err("this thconfig is already listed");
                }
                self.tracking.links.push(link);
            }
        }
        self.table_lines += 1;
        Ok(())
    }
}

/// The language of the first heading `## …` that names a section; French if there is none.
fn detect_language(lines: &[&str]) -> Language {
    lines
        .iter()
        .map(|line| line.trim())
        .find(|line| line.starts_with("## "))
        .and_then(|heading| {
            Language::ALL.into_iter().find(|language| {
                let labels = language.labels();
                [labels.links, labels.proposals, labels.state].contains(&heading)
            })
        })
        .unwrap_or_default()
}

/// Cells of a table row `| a | b |`, trimmed; `None` if the line is not a row.
fn table_cells(line: &str) -> Option<Vec<&str>> {
    let inner = line.strip_prefix('|')?.strip_suffix('|')?;
    Some(inner.split('|').map(str::trim).collect())
}

fn is_separator(cell: &str) -> bool {
    let dashes = cell.trim_matches(':');
    !dashes.is_empty() && dashes.chars().all(|character| character == '-')
}

/// The content of a code span `` `x` ``, if `text` is exactly one.
fn code_span(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('`')?.strip_suffix('`')?;
    (!inner.is_empty() && !inner.contains('`')).then_some(inner)
}

fn thconfig_path(text: &str) -> Result<String, &'static str> {
    let path = code_span(text).ok_or("the thconfig must be a path in a code span")?;
    if path.starts_with('/') || path.split('/').any(|part| part == ".." || part.is_empty()) {
        return Err("the thconfig must be a path relative to the root of the repository");
    }
    Ok(path.to_owned())
}

fn parse_link(cells: &[&str]) -> Result<Link, &'static str> {
    let [thconfig, cavity, do_not_publish, last_run] = cells else {
        return Err("a row of the table has four cells");
    };
    let cavity = match *cavity {
        "" => None,
        text => Some(
            CavityRef::parse(text)
                .ok_or("the cavity must be a uuid or the address of a ngkarst cavity")?,
        ),
    };
    let do_not_publish = match *do_not_publish {
        "" | "[ ]" => false,
        "[x]" | "[X]" => true,
        _ => return Err("the Do not publish cell must be [ ] or [x]"),
    };
    Ok(Link {
        thconfig: thconfig_path(thconfig)?,
        cavity,
        do_not_publish,
        last_run: (*last_run).to_owned(),
    })
}

fn parse_proposal(line: &str) -> Result<Proposal, &'static str> {
    let (accepted, rest) = if let Some(rest) = line.strip_prefix("- [ ] ") {
        (false, rest)
    } else if let Some(rest) = line
        .strip_prefix("- [x] ")
        .or_else(|| line.strip_prefix("- [X] "))
    {
        (true, rest)
    } else {
        return Err("a proposal starts with - [ ] or - [x]");
    };
    let rest = rest.trim_start();
    let end = rest
        .get(1..)
        .and_then(|after| after.find('`'))
        .map(|position| position + 2)
        .ok_or("a proposal starts with the path of a thconfig in a code span")?;
    Ok(Proposal {
        accepted,
        thconfig: thconfig_path(&rest[..end])?,
        text: rest[end..].to_owned(),
    })
}

/// Error of [`sync`] and [`read`].
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    /// The forge failed.
    #[error(transparent)]
    Forge(#[from] Error),
    /// A path cannot be written in the table: it holds `|`, `` ` `` or a line break.
    #[error(
        "the path `{0}` holds `|`, a backtick or a line break: the tracking issue cannot hold it"
    )]
    UnsupportedPath(String),
    /// The description that [`sync`] would write does not follow the format: the next run could
    /// not read it.
    #[error("the tracking issue would not be readable: {0}")]
    Unreadable(FormatError),
    /// The description does not follow the format.
    #[error("{} ({url})", .error)]
    Format {
        /// The error.
        error: FormatError,
        /// Address of the issue.
        url: String,
    },
}

/// The tracking issue and its content, if the repository has one.
///
/// # Errors
///
/// [`SyncError`] if the forge fails or the description does not follow the format.
pub fn read(forge: &dyn Forge) -> Result<Option<(Issue, Tracking)>, SyncError> {
    let Some(issue) = forge.find_open_issue(MARKER)? else {
        return Ok(None);
    };
    let tracking = Tracking::parse(&issue.body).map_err(|error| SyncError::Format {
        error,
        url: issue.url.clone(),
    })?;
    Ok(Some((issue, tracking)))
}

/// What [`sync`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    /// The issue did not exist: thkit opened it.
    Created,
    /// The description changed: thkit wrote it.
    Updated,
    /// The description did not change.
    Unchanged,
}

impl SyncAction {
    /// The word of the action, for a log.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Created => "opened",
            Self::Updated => "updated",
            Self::Unchanged => "unchanged",
        }
    }
}

/// One run on the tracking issue (rule S-33): reads it, or opens it, merges the projects
/// found, sets the last commit processed, and writes it back if it changed (rule S-34).
///
/// `language` is the language of an issue that this run opens. An issue that exists keeps its own
/// language.
///
/// # Errors
///
/// [`SyncError`] if the forge fails, the description does not follow the format, or a path
/// cannot be written in the table.
pub fn sync(
    forge: &dyn Forge,
    found: &[(String, String)],
    commit: Option<&str>,
    language: Language,
) -> Result<(Issue, Tracking, SyncAction), SyncError> {
    sync_with(forge, found, commit, language, |_| {})
}

/// Like [`sync`], and `edit` changes the merged content before it is written: the commands
/// that link and unlink projects use it to set cavities and proposals.
///
/// # Errors
///
/// [`SyncError`] if the forge fails, the description does not follow the format, or a path
/// cannot be written in the table.
pub fn sync_with(
    forge: &dyn Forge,
    found: &[(String, String)],
    commit: Option<&str>,
    language: Language,
    edit: impl FnOnce(&mut Tracking),
) -> Result<(Issue, Tracking, SyncAction), SyncError> {
    // Checked before any write: a row that `parse` cannot read would block every later run.
    if let Some((path, _)) = found
        .iter()
        .find(|(path, _)| path.contains(['|', '`', '\n', '\r']))
    {
        return Err(SyncError::UnsupportedPath(path.clone()));
    }
    let existing = read(forge)?;
    let mut tracking = existing.as_ref().map_or_else(
        || Tracking {
            language,
            ..Tracking::default()
        },
        |(_, tracking)| tracking.clone(),
    );
    tracking.merge(found);
    if let Some(commit) = commit {
        tracking.last_commit = Some(commit.to_owned());
    }
    edit(&mut tracking);
    let body = tracking.render();
    // What is written must be what `parse` reads, else every later run stops on this issue.
    Tracking::parse(&body).map_err(SyncError::Unreadable)?;
    let (issue, action) = match existing {
        None => (
            forge.create_issue(tracking.language.title(), &body)?,
            SyncAction::Created,
        ),
        Some((issue, _)) if issue.body == body => (issue, SyncAction::Unchanged),
        Some((issue, _)) => (
            forge.update_issue_body(issue.number, &body)?,
            SyncAction::Updated,
        ),
    };
    Ok((issue, tracking, action))
}

#[cfg(test)]
mod tests {
    use super::{CavityRef, Language, MARKER, SyncAction, Tracking, sync};
    use crate::{ChangedFile, Comment, Error, Forge, Issue};
    use std::cell::RefCell;

    const UUID: &str = "0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09";

    fn sample() -> String {
        format!(
            "{MARKER}\nThis issue is kept by thkit. Edit the Cavity and Do not publish columns: thkit keeps these edits.\n\
             To accept a proposal, write its cavity in the Cavity column. thkit rewrites the rest of this description.\n\n## Links\n\n\
             | thconfig | Cavity | Do not publish | Last run |\n|---|---|---|---|\n\
             | `zone-5/P9/cavite.thconfig` | {UUID} | [ ] | ok |\n\
             | `zone-7/A2/thconfig` |  | [x] | new |\n\n## Proposals\n\n\
             - [ ] `zone-7/A2/thconfig` → {UUID} (Gouffre A2) — same name\n\n## State\n\n\
             Last processed commit: `05089e17f58bd5de8fa204407989558f92404647`\n"
        )
    }

    #[test]
    fn reads_the_example_of_the_specification() {
        let tracking = Tracking::parse(&sample()).unwrap();
        assert_eq!(tracking.links.len(), 2);
        assert_eq!(
            tracking.links[0]
                .cavity
                .as_ref()
                .map(|cavity| cavity.uuid.as_str()),
            Some(UUID)
        );
        assert!(tracking.links[1].do_not_publish);
        assert_eq!(tracking.proposals[0].thconfig, "zone-7/A2/thconfig");
        assert_eq!(
            tracking.proposals[0].text,
            format!(" → {UUID} (Gouffre A2) — same name")
        );
        assert_eq!(
            tracking.last_commit.as_deref(),
            Some("05089e17f58bd5de8fa204407989558f92404647")
        );
    }

    #[test]
    fn reading_then_writing_changes_nothing() {
        let body = sample();
        assert_eq!(Tracking::parse(&body).unwrap().render(), body);
        let empty = Tracking::default().render();
        assert_eq!(Tracking::parse(&empty).unwrap(), Tracking::default());
        assert_eq!(Tracking::parse(&empty).unwrap().render(), empty);
    }

    #[test]
    fn reads_cavity_addresses() {
        let url = format!(
            "https://scasse.ngkarst.example/cavites/{}/",
            UUID.to_uppercase()
        );
        assert_eq!(
            CavityRef::parse(&url).map(|cavity| cavity.uuid),
            Some(UUID.to_owned())
        );
        assert_eq!(
            CavityRef::parse("https://x/entrees/0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09"),
            None
        );
        assert_eq!(CavityRef::parse("Gouffre A2"), None);
    }

    #[test]
    fn cites_the_line_of_a_format_error() {
        let body = sample().replace("| [x] |", "| yes |");
        let error = Tracking::parse(&body).unwrap_err();
        assert_eq!(error.line, 10);
        assert_eq!(
            error.to_string(),
            "tracking issue, line 10: the Do not publish cell must be [ ] or [x]: `| `zone-7/A2/thconfig` |  | yes | new |`"
        );
        for (from, to, reason) in [
            (
                "| ok |",
                "| ok | extra |",
                "a row of the table has four cells",
            ),
            (
                UUID,
                "Gouffre",
                "the cavity must be a uuid or the address of a ngkarst cavity",
            ),
            (
                "`zone-5/P9/cavite.thconfig`",
                "zone-5/P9",
                "the thconfig must be a path in a code span",
            ),
            ("## Proposals", "## Ideas", "unknown section"),
            (
                "- [ ] `zone-7",
                "* `zone-7",
                "a proposal starts with - [ ] or - [x]",
            ),
            (
                "`05089e17",
                "05089e17",
                "a commit SHA in a code span is expected",
            ),
        ] {
            let error = Tracking::parse(&sample().replacen(from, to, 1)).unwrap_err();
            assert_eq!(error.reason, reason, "{from} → {to}");
        }
        let doubled = sample().replace(
            "| `zone-7/A2/thconfig` |",
            "| `zone-5/P9/cavite.thconfig` |",
        );
        assert_eq!(
            Tracking::parse(&doubled).unwrap_err().reason,
            "this thconfig is already listed"
        );
        assert_eq!(
            Tracking::parse("no marker").unwrap_err().reason,
            "the marker of the tracking issue is missing"
        );
    }

    #[test]
    fn merging_keeps_the_human_cells() {
        let mut tracking = Tracking::parse(&sample()).unwrap();
        tracking.merge(&[
            (
                "zone-5/P9/cavite.thconfig".to_owned(),
                "ok, 2 exports".to_owned(),
            ),
            ("a/new/thconfig".to_owned(), "new".to_owned()),
        ]);
        let rows: Vec<_> = tracking
            .links
            .iter()
            .map(|link| {
                (
                    link.thconfig.as_str(),
                    link.cavity.is_some(),
                    link.do_not_publish,
                    link.last_run.as_str(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("a/new/thconfig", false, false, "new"),
                ("zone-5/P9/cavite.thconfig", true, false, "ok, 2 exports"),
                ("zone-7/A2/thconfig", false, true, "absent"),
            ]
        );
    }

    /// A forge in memory, with one optional issue.
    #[derive(Default)]
    struct Memory {
        issue: RefCell<Option<Issue>>,
        writes: RefCell<usize>,
    }

    impl Forge for Memory {
        fn issue(&self, _: u64) -> Result<Issue, Error> {
            Err(Error::Transport("not used by the tests".to_owned()))
        }
        fn find_open_issue(&self, marker: &str) -> Result<Option<Issue>, Error> {
            Ok(self
                .issue
                .borrow()
                .clone()
                .filter(|issue| issue.body.contains(marker)))
        }
        fn create_issue(&self, title: &str, body: &str) -> Result<Issue, Error> {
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
        fn update_issue_body(&self, _: u64, body: &str) -> Result<Issue, Error> {
            *self.writes.borrow_mut() += 1;
            let mut issue = self.issue.borrow().clone().unwrap();
            body.clone_into(&mut issue.body);
            *self.issue.borrow_mut() = Some(issue.clone());
            Ok(issue)
        }
        fn pr_comments(&self, _: u64) -> Result<Vec<Comment>, Error> {
            Err(Error::Transport("not used by the tests".to_owned()))
        }
        fn create_pr_comment(&self, _: u64, _: &str) -> Result<Comment, Error> {
            Err(Error::Transport("not used by the tests".to_owned()))
        }
        fn update_pr_comment(&self, _: u64, _: &str) -> Result<Comment, Error> {
            Err(Error::Transport("not used by the tests".to_owned()))
        }
        fn changed_files(&self, _: &str, _: &str) -> Result<Vec<ChangedFile>, Error> {
            Err(Error::Transport("not used by the tests".to_owned()))
        }
    }

    #[test]
    fn opens_then_keeps_a_human_correction_then_writes_only_on_change() {
        let forge = Memory::default();
        let found = [("c/thconfig".to_owned(), "new".to_owned())];
        let (_, _, action) = sync(&forge, &found, Some("aa"), Language::En).unwrap();
        assert_eq!(action, SyncAction::Created);

        let edited = forge.issue.borrow().as_ref().unwrap().body.replace(
            "| `c/thconfig` |  | [ ] |",
            &format!("| `c/thconfig` | {UUID} | [x] |"),
        );
        forge.update_issue_body(1, &edited).unwrap();

        let found = [("c/thconfig".to_owned(), "ok".to_owned())];
        let (_, tracking, action) = sync(&forge, &found, Some("bb"), Language::En).unwrap();
        assert_eq!(action, SyncAction::Updated);
        assert_eq!(
            tracking.links[0]
                .cavity
                .as_ref()
                .map(|cavity| cavity.uuid.as_str()),
            Some(UUID)
        );
        assert!(tracking.links[0].do_not_publish);
        assert_eq!(tracking.last_commit.as_deref(), Some("bb"));

        let (_, _, action) = sync(&forge, &found, Some("bb"), Language::En).unwrap();
        assert_eq!(action, SyncAction::Unchanged);
        assert_eq!(*forge.writes.borrow(), 3);
    }

    #[test]
    fn a_broken_issue_stops_the_run_with_its_address() {
        let forge = Memory::default();
        forge
            .create_issue("t", &format!("{MARKER}\n## Links\n\n| a |\n"))
            .unwrap();
        let error = sync(&forge, &[], None, Language::En).unwrap_err();
        assert_eq!(
            error.to_string(),
            "tracking issue, line 4: the header of the table is not the expected one: `| a |` \
             (https://forge/o/r/issues/1)"
        );
    }

    #[test]
    fn a_rendered_issue_reads_back_and_odd_paths_are_refused() {
        let mut tracking = Tracking::default();
        tracking.merge(&[("a/thconfig".to_owned(), "fails | at\nline 3".to_owned())]);
        let read = Tracking::parse(&tracking.render()).unwrap();
        assert_eq!(read.links[0].last_run, "fails / at line 3");

        let forge = Memory::default();
        for path in ["cave|2/thconfig", "a`b/thconfig", "a\nb/thconfig"] {
            let error = sync(
                &forge,
                &[(path.to_owned(), "new".to_owned())],
                None,
                Language::En,
            )
            .unwrap_err();
            assert!(error.to_string().contains("cannot hold it"), "{error}");
        }
        assert_eq!(*forge.writes.borrow(), 0);
    }

    #[test]
    fn what_cannot_be_read_back_is_never_written() {
        let forge = Memory::default();
        for path in [
            "../x/thconfig",
            "a//b/thconfig",
            "",
            "/abs/thconfig",
            "a/../b",
        ] {
            let error = sync(
                &forge,
                &[(path.to_owned(), "new".to_owned())],
                None,
                Language::En,
            )
            .unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("the tracking issue would not be readable"),
                "{path}: {error}"
            );
        }
        let error = sync(
            &forge,
            &[("c/thconfig".to_owned(), "new".to_owned())],
            Some("main"),
            Language::En,
        )
        .unwrap_err();
        assert!(error.to_string().contains("commit SHA"), "{error}");
        assert_eq!(*forge.writes.borrow(), 0);
    }

    #[test]
    fn the_state_needs_the_last_commit_line() {
        let body = sample().replace(
            "Last processed commit: `05089e17f58bd5de8fa204407989558f92404647`\n",
            "",
        );
        assert_eq!(
            Tracking::parse(&body).unwrap_err().reason,
            "`Last processed commit:` is expected in the section State"
        );
    }

    #[test]
    fn the_published_commit_is_optional_and_survives_a_round_trip() {
        let old = Tracking::parse(&sample()).unwrap();
        assert_eq!(old.last_published, None);
        let mut tracking = old;
        tracking.last_published = Some("bb".to_owned());
        let text = tracking.render();
        assert!(text.ends_with("Last published commit: `bb`\n"), "{text}");
        assert_eq!(Tracking::parse(&text).unwrap(), tracking);
        let bad = text.replace("`bb`", "bb");
        assert!(Tracking::parse(&bad).is_err());
    }

    const FRENCH_SAMPLE: &str = "<!-- thkit:tracking-issue v1 -->\n\
        Thkit tient cette issue. Modifiez les colonnes Cavité et Ne pas publier : thkit garde ces \
        modifications.\nPour accepter une proposition, écrivez sa cavité dans la colonne Cavité. \
        thkit réécrit le reste de cette description.\n\n## Liens\n\n\
        | thconfig | Cavité | Ne pas publier | Dernier passage |\n|---|---|---|---|\n\
        | `a/thconfig` |  | [ ] | new |\n\n## Propositions\n\n## État\n\n\
        Dernier commit traité : `aa`\nDernier commit publié : `bb`\n";

    #[test]
    fn french_is_the_default_and_reads_back() {
        assert_eq!(Language::default(), Language::Fr);
        let mut tracking = Tracking::default();
        tracking.merge(&[("a/thconfig".to_owned(), "new".to_owned())]);
        tracking.last_commit = Some("aa".to_owned());
        tracking.last_published = Some("bb".to_owned());
        assert_eq!(tracking.render(), FRENCH_SAMPLE);
        let read = Tracking::parse(FRENCH_SAMPLE).unwrap();
        assert_eq!(read, tracking);
        let none = Tracking::default().render();
        assert!(none.ends_with("Dernier commit traité : aucun\n"), "{none}");
        assert_eq!(Tracking::parse(&none).unwrap(), Tracking::default());
    }

    #[test]
    fn each_language_reads_back_what_it_writes() {
        for language in [Language::Fr, Language::En] {
            let mut tracking = Tracking {
                language,
                ..Tracking::default()
            };
            tracking.merge(&[("a/thconfig".to_owned(), "ok".to_owned())]);
            let text = tracking.render();
            assert_eq!(Tracking::parse(&text).unwrap(), tracking, "{text}");
        }
    }

    #[test]
    fn an_english_issue_stays_english_and_a_new_one_takes_the_language() {
        let forge = Memory::default();
        let found = [("c/thconfig".to_owned(), "new".to_owned())];
        let (issue, tracking, _) = sync(&forge, &found, Some("aa"), Language::En).unwrap();
        assert_eq!(tracking.language, Language::En);
        assert_eq!(
            issue.title,
            "thkit: links between Therion projects and ngkarst"
        );
        let (issue, tracking, action) = sync(&forge, &found, Some("bb"), Language::Fr).unwrap();
        assert_eq!(action, SyncAction::Updated);
        assert_eq!(tracking.language, Language::En);
        assert!(issue.body.contains("## Links"), "{}", issue.body);

        let forge = Memory::default();
        let (issue, tracking, _) = sync(&forge, &found, Some("aa"), Language::Fr).unwrap();
        assert_eq!(tracking.language, Language::Fr);
        assert_eq!(
            issue.title,
            "thkit : liens entre projets Therion et ngkarst"
        );
        assert!(issue.body.contains("## Liens"), "{}", issue.body);
    }

    #[test]
    fn a_mixed_language_is_refused_with_its_line() {
        let body = FRENCH_SAMPLE.replace("## Propositions", "## Proposals");
        let error = Tracking::parse(&body).unwrap_err();
        assert_eq!((error.line, error.reason.as_str()), (11, "unknown section"));
        let body = FRENCH_SAMPLE.replace("| Cavité |", "| Cavity |");
        assert_eq!(
            Tracking::parse(&body).unwrap_err().reason,
            "the header of the table is not the expected one"
        );
    }

    #[test]
    fn reads_a_language_from_its_name() {
        assert_eq!("fr".parse(), Ok(Language::Fr));
        assert_eq!("en".parse(), Ok(Language::En));
        assert!(
            "de".parse::<Language>()
                .unwrap_err()
                .contains("`fr` or `en`")
        );
    }
}
