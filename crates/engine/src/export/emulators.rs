//! Emulators chosen at a destination: what the last export wrote there, so that the next one
//! can take back a choice that isn't made any more, and leave alone one that someone changed
//! there.

use super::Request;
use crate::Result;
use crate::catalog::Catalog;

/// Gives the remembered destination with this token what the export of `request` wrote. The
/// yes answers to choices changed there are used up.
pub(super) fn remember(catalog: &Catalog, token: &str, request: &Request) -> Result<()> {
    catalog.batch(|| {
        let mut destinations = catalog.destinations()?.into_iter();
        let Some(mut found) = destinations.find(|d| d.token.as_deref() == Some(token)) else {
            return Ok(());
        };
        let Some(app) = found.apps.iter_mut().find(|app| app.target == request.target) else {
            return Ok(());
        };
        app.emulators.written = request.emulators.written.clone();
        app.emulators.replace.clear();
        catalog.set_apps(found.id, &found.apps)
    })
}

#[cfg(test)]
mod tests;
