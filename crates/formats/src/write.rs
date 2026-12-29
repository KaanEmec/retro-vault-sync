//! Renders the list files of one export.

use crate::model::{ExportGame, Rendered};
use crate::rules::Target;

/// What is at the destination now. Paths are relative to the export root, with `/`.
pub struct Destination<'a> {
    /// The bytes of a file, or `None` when there is no such file. If a file is there and can't
    /// be read, the export has to stop, because the list would lose what is in it.
    pub read: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// Names of the files directly in a folder.
    pub files: &'a dyn Fn(&str) -> Vec<String>,
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum WriteError {
    /// Only targets with absolute paths in their lists need it.
    #[error("{0} needs to know where the device keeps the exported folder, such as {1}")]
    DeviceRoot(String, &'static str),
}

/// Every list file of the target with these games in it, merged with what is there.
///
/// A list that needs no change is returned with the bytes it has. Games may come in any order
/// and from several systems.
///
/// `root_on_device` is the export root as the device names it, such as `/storage/1A2B-3C4D`.
/// Pass `None` when nobody knows it. The rule file fills it in where it is always the same.
pub fn render(
    _target: &Target,
    _root_on_device: Option<&str>,
    _games: &[ExportGame],
    _destination: &Destination,
) -> Result<Rendered, WriteError> {
    Ok(Rendered::default())
}
