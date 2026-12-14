//! Visitors of the Therion tree (`docs/specs/spec-visiteurs.md`).
//!
//! - [`corpus`]: projects loaded together, one tree per file.
//! - [`visit`]: the [`Visitor`] trait and the traversals, file by file or by survey tree.
//! - [`inventory`]: the inventory of surveys, scraps and maps.
//! - [`check`]: inclusions not found and orphan files.
//! - [`edit`]: edits and moves, applied together, with a dry run.
//! - [`relocate`]: move or rename a file, with the paths that name it.
//! - [`rename`]: rename a survey, with the references that go through it.
//! - [`comparator`]: compile a project with Therion before and after a batch, and compare.

pub mod check;
pub mod comparator;
pub mod corpus;
pub mod edit;
pub mod inventory;
pub mod relocate;
pub mod rename;
pub mod visit;

pub use check::Check;
pub use comparator::{CompareError, Comparison, SurveyRename, Therion, Verdict, compare};
pub use corpus::{Corpus, CorpusError, CorpusFile};
pub use edit::{Batch, ChangedLine, Edit, EditError, Move, Plan, PlannedFile, quote};
pub use inventory::{Inventory, Object, ObjectKind};
pub use relocate::{TransformError, move_file};
pub use rename::rename_survey;
pub use visit::{Context, Visitor, walk_file, walk_files, walk_surveys};
