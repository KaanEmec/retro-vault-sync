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
use std::collections::BTreeSet;
use std::path::Path;

/// Folders that the app has written to.
pub(crate) struct OwnCard {
    /// More than one when the parts of the library lie apart.
    manifests: Vec<Manifest>,
    /// The variants of the product, such as ES-DE on Linux and on Windows.
    targets: Vec<&'static Target>,
}

impl OwnCard {
    /// Looks for the app's records in these folders of a library and in those above them.
    pub fn find(folders: &BTreeSet<&Path>, product: &str) -> Result<Option<OwnCard>> {
        let above: BTreeSet<&Path> = folders.iter().flat_map(|folder| folder.ancestors()).collect();
        let written = above.into_iter().filter(|folder| folder.join(FOLDER).is_dir());
        let manifests: Vec<Manifest> =
            written.map(|folder| Manifest::load(folder, &[])).collect::<Result<_>>()?;
        let targets = rules::all().iter().filter(|target| target.product == product).collect();
        Ok((!manifests.is_empty()).then_some(OwnCard { manifests, targets }))
    }

    /// Whether the app made this picture from one that the game has. One that can't be read isn't
    /// known as such, and copying it says what is wrong.
    pub fn is_copy(&self, picture: &Path, release: &Release) -> bool {
        let made_from = |manifest| {
            let path = Manifest::relative(manifest, picture)?;
            let found = picture.metadata().ok()?;
            match manifest.owner(&path, picture, &found, &()).ok()? {
                Owner::App(entry) => Some(&entry.made_from),
                Owner::Someone => None,
            }
        };
        let Some(made_from) = self.manifests.iter().find_map(made_from) else { return false };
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
        if !self.manifests.iter().any(|manifest| manifest.has(&entry.path)) {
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
