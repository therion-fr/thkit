//! The inventory: every survey, scrap and map defined (rule V-25 of
//! `docs/specs/spec-visiteurs.md`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use thkit_parser::Project;
use thkit_parser::tree::{Command, Position, Typed};

use crate::corpus::{Corpus, CorpusError};
use crate::visit::{Context, Visitor, walk_files};

/// Kind of an object of the inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ObjectKind {
    /// `survey`
    Survey,
    /// `scrap`
    Scrap,
    /// `map`
    Map,
}

impl ObjectKind {
    /// The Therion command.
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::Survey => "survey",
            Self::Scrap => "scrap",
            Self::Map => "map",
        }
    }
}

/// An object defined in the corpus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// Its kind.
    pub kind: ObjectKind,
    /// Its full name: `name@survey.survey…` for a scrap or a map, `name.survey…` for a survey;
    /// innermost survey first, as Therion writes it.
    pub name: String,
    /// The file that defines it.
    pub file: PathBuf,
    /// Where its name stands.
    pub position: Position,
}

/// How many surveys and scraps the files of a project define.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// The `survey` commands.
    pub surveys: usize,
    /// The `scrap` commands.
    pub scraps: usize,
}

/// The visitor of the inventory.
#[derive(Debug, Default)]
pub struct Inventory {
    /// The objects, in the order of the files.
    pub objects: Vec<Object>,
}

impl Inventory {
    /// The inventory of a corpus.
    ///
    /// # Errors
    ///
    /// [`CorpusError::Io`] if a file cannot be read.
    pub fn of(corpus: &Corpus) -> Result<Self, CorpusError> {
        let mut inventory = Self::default();
        walk_files(corpus, &mut inventory)?;
        Ok(inventory)
    }

    /// The surveys and the scraps that the files of `project` define. A file that two projects
    /// read counts for both.
    #[must_use]
    pub fn counts(&self, project: &Project) -> Counts {
        let files: HashSet<&Path> = project
            .files
            .iter()
            .map(|file| file.path.as_path())
            .collect();
        let mut counts = Counts::default();
        for object in &self.objects {
            if files.contains(object.file.as_path()) {
                match object.kind {
                    ObjectKind::Survey => counts.surveys += 1,
                    ObjectKind::Scrap => counts.scraps += 1,
                    ObjectKind::Map => {}
                }
            }
        }
        counts
    }
}

impl Visitor for Inventory {
    fn command(&mut self, command: &Command, context: &Context<'_>) {
        let (kind, id) = match command.typed {
            Typed::Survey { id } => (ObjectKind::Survey, id),
            Typed::Scrap { id } => (ObjectKind::Scrap, id),
            Typed::Map { id } => (ObjectKind::Map, id),
            _ => return,
        };
        let Some(arg) = command.arg(id) else {
            return;
        };
        let survey = full_name(context.surveys);
        let name = match (kind, survey.is_empty()) {
            (_, true) => arg.text.clone(),
            (ObjectKind::Survey, false) => format!("{}.{survey}", arg.text),
            (_, false) => format!("{}@{survey}", arg.text),
        };
        self.objects.push(Object {
            kind,
            name,
            file: context.file.path.clone(),
            position: arg.position,
        });
    }
}

/// The Therion full name of a survey path given outermost first: `inner.….outer`.
#[must_use]
pub fn full_name(outermost_first: &[String]) -> String {
    let mut names: Vec<&str> = outermost_first.iter().map(String::as_str).collect();
    names.reverse();
    names.join(".")
}

#[cfg(test)]
mod tests {
    use thkit_testkit::TempTree;

    use super::{Counts, Inventory};
    use crate::corpus::Corpus;

    #[test]
    fn a_file_that_two_projects_read_counts_for_both() {
        let tree = TempTree::new(
            "counts",
            &[
                ("a/thconfig", b"source c.th\nsource ../shared.th\n"),
                (
                    "a/c.th",
                    b"survey c\nsurvey d\nendsurvey\nscrap s1\nendscrap\nendsurvey\n",
                ),
                ("b/thconfig", b"source ../shared.th\n"),
                (
                    "shared.th",
                    b"survey e\nscrap s2\nendscrap\nmap m\nendmap\nendsurvey\n",
                ),
            ],
        );
        let corpus = Corpus::load(
            tree.root(),
            &[tree.path("a/thconfig"), tree.path("b/thconfig")],
        )
        .unwrap();
        let inventory = Inventory::of(&corpus).unwrap();
        let counts = |index: usize| inventory.counts(&corpus.projects[index]);
        assert_eq!(
            counts(0),
            Counts {
                surveys: 3,
                scraps: 2
            }
        );
        assert_eq!(
            counts(1),
            Counts {
                surveys: 1,
                scraps: 1
            }
        );
    }
}
