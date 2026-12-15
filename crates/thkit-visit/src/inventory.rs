//! The inventory: every survey, scrap and map defined (rule V-25 of
//! `docs/specs/spec-visiteurs.md`).

use std::path::PathBuf;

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
