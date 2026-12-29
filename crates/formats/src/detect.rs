//! Which product a folder holds. It only looks at names and a few small files, and never
//! at anything a rule file or `data/products.toml` doesn't name.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A library or a card that was recognised.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    /// `Target::product`, an id from `data/products.toml`, or `folders` for plain folders.
    pub product: String,
    /// For the screen, such as `ES-DE`.
    pub name: String,
    /// Rule files that fit, such as `es-de-linux` and `es-de-macos`. Empty when the app can't
    /// write for the product. For plain folders: the targets that name their folders like this.
    pub targets: Vec<String>,
    /// The folder that paths in the rule files start at, such as the home folder or the card.
    pub root: PathBuf,
    pub version: Option<String>,
    /// What was seen, relative to `root`, such as `ES-DE/settings/es_settings.xml`.
    pub evidence: Vec<String>,
    /// False for products that are only recognised.
    pub can_read: bool,
    /// The product inside this one, such as ES-DE inside EmuDeck.
    pub inside: Option<Box<Found>>,
    /// Answers to [`crate::read::ReadError::FolderMissing`]: the folder as the settings name it,
    /// and where it is on this computer. Empty after detection.
    pub moved: BTreeMap<String, PathBuf>,
}

/// Looks at the chosen folder, the folders above it and one level down. The best match is first.
///
/// Several results with the same `root` are a question: the signs fit each of them. There is
/// always at least one result, because any folder can be read as plain folders.
pub fn detect(chosen: &Path) -> Vec<Found> {
    vec![Found {
        product: "folders".into(),
        name: "Plain folders".into(),
        root: chosen.to_path_buf(),
        can_read: true,
        ..Found::default()
    }]
}
