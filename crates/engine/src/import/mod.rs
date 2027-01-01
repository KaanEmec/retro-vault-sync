//! From a source into the vault.
//!
//! [`source::Source`] reads the source once and needs no vault. [`plan::plan`] compares it with
//! the vault and the person's choices, as often as they change. [`selection`] is which games
//! the choices take. [`begin`] gives it a number,
//! [`run`] does the work and `batch` lists it in the catalog. [`again`] handles games that the
//! vault has already, with `known` for their files, and [`enrich`] settles what may replace
//! their media and details. [`undo`] takes back the last import. [`recognise::recognise`] then
//! reads all new files for their hashes, in the background.

pub mod again;
mod arcade;
mod batch;
pub mod copy;
pub mod enrich;
pub mod journal;
mod known;
mod layout;
pub mod leftovers;
pub mod match_certainty;
mod pictures;
pub mod plan;
pub mod recognise;
pub(crate) mod saves;
pub mod selection;
pub mod source;
mod stage;
mod tables;
#[cfg(test)]
mod tests;
mod titles;
mod tree;
pub mod undo;

pub use again::compare;
pub use copy::run;
pub use enrich::{Answer, Answered, Difference, Kind, Limit, Overwrite, Rule, differences};
pub use journal::{DiscardPreview, Report, begin, discard, discard_preview, journal};
pub use plan::{Choices, Goal, ImportPlan, plan, suggest_drive};
pub use recognise::recognise;
pub use selection::{GameRow, ListRow, games, imported_last, lists, remembered};
pub use source::{Lists, Request, Source};
pub use undo::{ImportUndo, can_undo, undo, undo_preview, was_undone};
