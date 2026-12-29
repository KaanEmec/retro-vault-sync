//! One reader per family of launchers. Each has `read(&Found)`.
//!
//! A reader returns what the product's own files say. It doesn't group discs, and it doesn't
//! invent entries for games that no list mentions: the engine finds those itself.
pub mod emulationstation;
pub mod es_de;
pub mod folders;
pub mod handheld;
pub mod minui;
pub mod muos;

use crate::detect::Found;
use crate::model::SourceLibrary;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ReadError {
    #[error("{name} is recognised, but the app can't read it yet")]
    NotYet { name: String },
    #[error("{}: {problem}", path.display())]
    Unreadable { path: PathBuf, problem: String },
    /// The settings name a folder that isn't on this computer. Put the answer into
    /// [`Found::moved`] with `configured` as the key, and read again.
    #[error("the {holds} folder {configured:?} from the settings isn't on this computer")]
    FolderMissing {
        /// `games`, `lists` or `artwork`.
        holds: &'static str,
        configured: String,
        /// A folder that is probably meant.
        suggestion: Option<PathBuf>,
    },
}

type Reader = fn(&Found) -> Result<SourceLibrary, ReadError>;

/// The reader of a product, or `None` when the app only recognises it.
fn reader(product: &str) -> Option<Reader> {
    Some(match product {
        "es-de" | "emudeck" | "retrodeck" => es_de::read,
        "folders" | "es-de-roms" => folders::read,
        "emulationstation" | "retropie" | "batocera" | "knulli" | "retrobat" | "arkos"
        | "darkos" | "rocknix" | "amberelec" | "emuelec" => emulationstation::read,
        "onion" | "miyoo-stock" | "trimui" | "crossmix" | "spruceos" | "allium" | "koriki"
        | "anbernic-stock" | "garlicos" => handheld::read,
        "minui" | "nextui" | "myminui" | "pakui" => minui::read,
        "muos" => muos::read,
        _ => return None,
    })
}

pub fn can_read(product: &str) -> bool {
    reader(product).is_some()
}

/// Reads a recognised library. It never writes.
pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    match reader(&found.product) {
        Some(read) => read(found),
        None => Err(ReadError::NotYet { name: found.name.clone() }),
    }
}
