//! The list of arcade sets, a DAT file. It may not be shipped, so the person chooses their own,
//! and the vault remembers where it is.

use crate::error::{ApiError, Result};
use crate::log;
use crate::state::{App, lock};
use engine::arcade_list;
use formats::arcade::SetList;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ArcadeList {
    pub path: Option<PathBuf>,
    /// False when the chosen file is gone or no longer such a list. Work goes on without it.
    pub readable: bool,
}

/// The list of the open vault, or the one chosen before the first vault exists.
pub fn chosen(app: &App) -> Result<Option<PathBuf>> {
    match app.vault() {
        Ok(vault) => Ok(vault.catalog.arcade_list()?),
        Err(_) => Ok(lock(&app.arcade_list).clone()),
    }
}

/// The chosen list with its content.
pub fn open(app: &App) -> Result<(ArcadeList, Option<Arc<SetList>>)> {
    let Some(path) = chosen(app)? else { return Ok(Default::default()) };
    let list = arcade_list::read(&path)
        .map_err(ApiError::from)
        .inspect_err(|error| log::failure(app, "reading the arcade list", error))
        .ok();
    Ok((ArcadeList { path: Some(path), readable: list.is_some() }, list))
}

/// Takes a list for this vault, or none. A file that isn't one is refused, and nothing changes.
/// The arcade games of the vault are then compared with it in the background.
pub fn choose_arcade_list(app: &Arc<App>, path: Option<PathBuf>) -> Result<()> {
    if let Some(path) = &path {
        arcade_list::read(path)?;
    }
    if app.vault().is_err() {
        *lock(&app.arcade_list) = path;
        return Ok(());
    }
    app.change(|vault| Ok(vault.catalog.set_arcade_list(path.as_deref())?))?;
    app.hashing.stop();
    crate::import::recognise_games(app);
    Ok(())
}
