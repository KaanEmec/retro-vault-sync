//! From a source into the vault.
//!
//! [`source::Source`] reads the source once and needs no vault. [`plan::plan`] compares it with
//! the vault and the person's choices, as often as they change. [`copy::run`] does the work,
//! and [`again`] handles games that the vault has already.

pub mod again;
pub mod arcade;
pub mod copy;
mod pictures;
pub mod plan;
mod saves;
pub mod recognise;
pub mod source;
mod stage;
#[cfg(test)]
mod tests;
mod titles;

pub use copy::{DiscardPreview, Report, discard, discard_preview, journal, run};
pub use again::compare;
pub use plan::{Choices, Goal, ImportPlan, plan, suggest_drive};
pub use recognise::recognise;
pub use source::{Lists, Request, Source};
