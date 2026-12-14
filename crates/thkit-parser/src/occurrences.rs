//! Occurrences of names and paths in a file (rule P-21 of `docs/specs/spec-parseur.md`).

use std::path::PathBuf;

use crate::tree::{Arg, Command, LineKind, Node, Position, SourceFile, Typed};
use crate::typed::TypedOption;

/// What an occurrence is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OccurrenceKind {
    /// `survey <id>`.
    SurveyDefinition,
    /// `scrap <id>`.
    ScrapDefinition,
    /// `map <id>`.
    MapDefinition,
    /// A station: `equate`, `fix`, `-entrance`.
    StationReference,
    /// An object: `join`, `select`.
    ObjectReference,
    /// A survey: `-survey`.
    SurveyReference,
    /// A coordinate system: `cs`.
    CoordinateSystem,
    /// A file: `input`, `source`, `import`, `export -o`, `bitmap`, `map-image`, `-sketch`, the
    /// background image of `XTherion`.
    Path,
}

/// One occurrence of a name or a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    /// What it is.
    pub kind: OccurrenceKind,
    /// The text, as Therion reads it.
    pub text: String,
    /// The file that holds it.
    pub file: PathBuf,
    /// Where it starts.
    pub position: Position,
}

/// The occurrences of a file, in the order of the file.
#[must_use]
pub fn occurrences(file: &SourceFile) -> Vec<Occurrence> {
    let mut found = Vec::new();
    collect(file, &file.nodes, &mut found);
    found
}

fn collect(file: &SourceFile, nodes: &[Node], found: &mut Vec<Occurrence>) {
    for node in nodes {
        match node {
            Node::Line(line) => {
                if let LineKind::XTherion { image: Some(image) } = &line.kind {
                    push(file, OccurrenceKind::Path, image, found);
                }
            }
            Node::Command(command) => command_occurrences(file, command, found),
            Node::Block(block) => {
                command_occurrences(file, &block.open, found);
                collect(file, &block.nodes, found);
            }
        }
    }
}

fn push(file: &SourceFile, kind: OccurrenceKind, arg: &Arg, found: &mut Vec<Occurrence>) {
    found.push(Occurrence {
        kind,
        text: arg.text.clone(),
        file: file.path.clone(),
        position: arg.position,
    });
}

fn command_occurrences(file: &SourceFile, command: &Command, found: &mut Vec<Occurrence>) {
    let mut add = |kind, index: usize| {
        if let Some(arg) = command.arg(index) {
            push(file, kind, arg, found);
        }
    };
    match &command.typed {
        Typed::Generic => {}
        Typed::Survey { id } => add(OccurrenceKind::SurveyDefinition, *id),
        Typed::Scrap { id } => add(OccurrenceKind::ScrapDefinition, *id),
        Typed::Map { id } => add(OccurrenceKind::MapDefinition, *id),
        Typed::Input { path }
        | Typed::Source { path }
        | Typed::Import { path }
        | Typed::Bitmap { path }
        | Typed::MapImage { path } => add(OccurrenceKind::Path, *path),
        Typed::Export { output } => {
            if let Some(output) = output {
                add(OccurrenceKind::Path, *output);
            }
        }
        Typed::Equate { stations } => {
            for station in stations {
                add(OccurrenceKind::StationReference, *station);
            }
        }
        Typed::Join { objects } => {
            for object in objects {
                add(OccurrenceKind::ObjectReference, *object);
            }
        }
        Typed::Fix { station } => add(OccurrenceKind::StationReference, *station),
        Typed::Cs { system } => add(OccurrenceKind::CoordinateSystem, *system),
        Typed::Select { object } => add(OccurrenceKind::ObjectReference, *object),
    }
    for option in &command.options {
        match *option {
            TypedOption::Sketch { path } => add(OccurrenceKind::Path, path),
            TypedOption::Entrance { station } => add(OccurrenceKind::StationReference, station),
            TypedOption::Survey { id } => add(OccurrenceKind::SurveyReference, id),
        }
    }
}
