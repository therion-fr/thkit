//! Visitors of the Therion tree (`docs/specs/spec-visiteurs.md`).
//!
//! - [`corpus`]: projects loaded together, one tree per file.
//! - [`visit`]: the [`Visitor`] trait and the traversals, file by file or by survey tree.
//! - [`inventory`]: the inventory of surveys, scraps and maps.
//! - [`edit`]: edits and moves, applied together, with a dry run.

pub mod corpus;
pub mod edit;
pub mod inventory;
pub mod visit;

pub use corpus::{Corpus, CorpusError};
pub use edit::{Batch, ChangedLine, Edit, EditError, Move, Plan, PlannedFile, quote};
pub use inventory::{Inventory, Object, ObjectKind};
pub use visit::{Context, Visitor, walk_file, walk_files, walk_surveys};
