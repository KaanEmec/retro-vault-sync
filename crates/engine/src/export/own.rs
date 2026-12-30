//! Knows the app's own work again when a card that it filled is imported. A launcher keeps less
//! than the vault does, such as a rating in steps of a tenth or a smaller cover. What only
//! differs because of that is no news.

use super::artwork::recipe;
use super::manifest::{FOLDER, Manifest, Owner};
use crate::Result;
use crate::catalog::releases::Release;
use formats::model::{ExportGame, Field, SourceEntry};
use formats::rules::{self, Target};
use formats::write::{Kept, kept};
use std::path::Path;

/// A folder that the app has written to.
pub(crate) struct OwnCard {
    manifest: Manifest,
    /// The variants of the product, such as ES-DE on Linux and on Windows.
    targets: Vec<&'static Target>,
}

impl OwnCard {
    /// Looks for the app's record in the folder of a library and in those above it.
    pub fn find(folder: &Path, product: &str) -> Result<Option<OwnCard>> {
        let Some(root) = folder.ancestors().find(|root| root.join(FOLDER).is_dir()) else {
            return Ok(None);
        };
        let targets = rules::all().iter().filter(|target| target.product == product).collect();
        Ok(Some(OwnCard { manifest: Manifest::load(root, &[])?, targets }))
    }

    /// Whether the app made this picture from one that the game has. One that can't be read isn't
    /// known as such, and copying it says what is wrong.
    pub fn is_copy(&self, picture: &Path, release: &Release) -> bool {
        let made_from = || {
            let path = self.manifest.relative(picture)?;
            let found = picture.metadata().ok()?;
            match self.manifest.owner(&path, picture, &found, &()).ok()? {
                Owner::App(entry) => Some(&entry.made_from),
                Owner::Someone => None,
            }
        };
        let Some(made_from) = made_from() else { return false };
        release.media.iter().any(|media| {
            let sha256 = media.file.sha256.as_deref().unwrap_or_default();
            let mut slots = self.targets.iter().flat_map(|target| &target.media);
            slots.any(|slot| recipe(sha256, media.kind, slot) == *made_from)
        })
    }

    /// Whether the launcher would show `value` for what the vault has, or had before an edit.
    pub fn is_echo(
        &self,
        entry: &SourceEntry,
        release: &Release,
        field: Field,
        value: &str,
    ) -> bool {
        let Some(known) = release.fields.get(&field) else { return false };
        if !self.manifest.has(&entry.path) {
            return false;
        }
        let path = entry.key.strip_prefix(&entry.folder).unwrap_or(&entry.key);
        let ours = [known.shown(), known.imported.as_deref()];
        ours.into_iter().flatten().any(|ours| {
            let game = ExportGame {
                system: release.system.clone(),
                folder: entry.folder.clone(),
                entry: path.trim_start_matches('/').into(),
                fields: [(field, ours.to_string())].into(),
                ..ExportGame::default()
            };
            self.targets.iter().any(|target| match kept(target, &game, field) {
                Kept::Same => ours == value,
                Kept::As(there) => there == value,
                Kept::Nothing | Kept::Perhaps => false,
            })
        })
    }
}
