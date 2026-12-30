//! The computer's bin, for files that a person may want back.

use crate::vault::Vault;
use crate::{Error, Result};
use std::io;
use std::path::Path;

/// Puts a file or a folder into the bin. Some network drives have none.
pub(crate) fn put(path: &Path) -> io::Result<()> {
    #[allow(unused_mut)]
    let mut bin = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        // The other way asks for permission to control the Finder.
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        bin.set_delete_method(DeleteMethod::NsFileManager);
    }
    bin.delete(path).map_err(io::Error::other)
}

/// Clears the place of a file that gets its bytes back. A file that stands there was changed,
/// perhaps on purpose, so without a bin it stays and the error says so.
pub(crate) fn make_room(vault: &Vault, path: &str) -> Result<()> {
    let place = vault.resolve(path)?;
    if place.symlink_metadata().is_err() {
        return Ok(());
    }
    (vault.bin)(&place).map_err(|e| {
        Error::Refused(format!("{path} was changed and stays, because the bin can't take it: {e}"))
    })
}
