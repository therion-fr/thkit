//! Visitors of the Therion tree (`docs/specs/spec-visiteurs.md`).
//!
//! - [`corpus`]: projects loaded together, with their inclusions; each file is parsed on demand.
//! - [`visit`]: the [`Visitor`] trait and the traversals, file by file or by survey tree.
//! - [`inventory`]: the inventory of surveys, scraps and maps.
//! - [`check`]: inclusions not found and orphan files.
//! - [`edit`]: edits and moves, applied together, with a dry run.
//! - [`mod@references`]: every path that the projects read, with its line and its target.
//! - [`relocate`]: move or rename a file, with the paths that name it.
//! - [`rename`]: rename a survey, with the references that go through it.
//! - [`comparator`]: compile a project with Therion before and after a batch, and compare.
//! - [`compile`]: compile a project for its publication, and list the files that Therion wrote.
//! - [`failure`]: the text of a failed Therion run, with the first error of MetaPost.
//! - [`model`]: the header of a Survex 3D model, with its coordinate system.
//!
//! A visitor that counts the `equate` commands (the example of the developer guide,
//! `docs/book/en/src/developer/visitors.md`):
//!
//! ```
//! use thkit_parser::tree::{Command, Typed};
//! use thkit_visit::{Context, Corpus, Visitor, walk_files};
//!
//! /// Counts the `equate` commands of each file.
//! #[derive(Default)]
//! struct Equates(usize);
//!
//! impl Visitor for Equates {
//!     fn command(&mut self, command: &Command, _: &Context<'_>) {
//!         if matches!(command.typed, Typed::Equate { .. }) {
//!             self.0 += 1;
//!         }
//!     }
//! }
//!
//! fn count(corpus: &Corpus) -> Result<usize, thkit_visit::CorpusError> {
//!     let mut equates = Equates::default();
//!     walk_files(corpus, &mut equates)?;
//!     Ok(equates.0)
//! }
//! ```

pub mod check;
pub mod comparator;
pub mod compile;
pub mod corpus;
pub mod edit;
pub mod entrances;
pub mod failure;
pub mod inventory;
pub mod lfs;
pub mod model;
pub mod references;
pub mod relocate;
pub mod rename;
pub mod visit;

pub use check::Check;
pub use comparator::{CompareError, Comparison, SurveyRename, Therion, Verdict, compare};
pub use compile::{Compiled, Compiler, MODEL, Output};
pub use corpus::{Corpus, CorpusError, CorpusFile};
pub use edit::{Batch, ChangedLine, Edit, EditError, Move, Plan, PlannedFile, quote};
pub use entrances::{Exporter, ProjectEntrance};
pub use failure::{MetaPostErrors, failure_log, metapost_errors, summary_line};
pub use inventory::{Counts, Inventory, Object, ObjectKind};
pub use model::{HeaderError, ModelHeader, read_model_header};
pub use references::{Reference, references};
pub use relocate::{TransformError, move_file};
pub use rename::{rename_survey, rename_survey_names};
pub use visit::{Context, Visitor, walk_file, walk_files, walk_surveys};
