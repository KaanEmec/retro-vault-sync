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
mod recognise;
pub mod source;
mod stage;
#[cfg(test)]
mod tests;
mod titles;

pub use copy::{Report, discard, run};
pub use recognise::{look_up, recognise};
pub use plan::{Choices, ImportPlan, plan};
pub use source::{Lists, Request, Source};
