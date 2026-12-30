//! Names to show for paths.

use std::path::Path;

/// The last part of a place on this computer. A drive has only its path.
pub fn place_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
