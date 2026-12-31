//! The vault: one folder with the games, artwork and system files, and one SQLite catalog.
//! No Tauri here, so everything can be tested without a window.

pub mod arcade_list;
pub mod backup;
mod bin;
pub mod catalog;
pub mod copy;
pub mod drive;
mod durable;
pub mod error;
pub mod export;
mod file_names;
pub mod group;
pub mod hash;
pub mod health;
pub mod identify;
pub mod import;
pub mod locate;
pub mod lookup;
pub mod manage;
pub mod media;
pub mod new_version;
pub mod online_sources;
pub mod progress;
pub mod reference;
pub mod saves;
pub mod scan;
pub mod system_files;
#[cfg(test)]
mod testing;
pub mod vault;

pub use error::{Error, Result};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
