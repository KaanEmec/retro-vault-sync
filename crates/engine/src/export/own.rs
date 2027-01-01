//! Knows the app's own work again when a card that it filled is imported. A launcher keeps less
//! than the vault does, such as a rating in steps of a tenth or a smaller cover. What only
//! differs because of that is no news.

use super::artwork::recipe;
use super::manifest::{Manifest, Owner};
use super::records::records_around;
use crate::Result;
use crate::catalog::releases::Release;
use formats::model::{ExportGame, Field, Fields, SourceEntry};
use formats::rules::{self, Target};
use formats::versions::{plain, with_version};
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
        let manifests: Vec<Manifest> = records_around(folders).collect::<Result<_>>()?;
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

    /// Takes out of a game's details what the launcher only shows because the app wrote it there.
    /// A title that is the person's loses the version that the app put behind it.
    pub fn take_echoes(&self, entries: &[SourceEntry], release: &Release, details: &mut Fields) {
        let is_echo =
            |field, value: &str| entries.iter().any(|e| self.is_echo(e, release, field, value));
        details.retain(|field, value| !is_echo(*field, value));
        let version = release.shown(Field::Revision).unwrap_or_default();
        if let Some(title) = details.get_mut(&Field::Title)
            && plain(release.title(), version).is_none()
            && let Some(without) = plain(title, version)
            && entries.iter().any(|entry| self.has(entry))
        {
            *title = without.to_string();
        }
    }

    /// Whether the app wrote the file of this entry.
    fn has(&self, entry: &SourceEntry) -> bool {
        self.manifests.iter().any(|manifest| manifest.has(&entry.path))
    }

    /// Whether the launcher would show `value` for what the vault has, or had before an edit. A
    /// title also with the game's version behind it, as an export gives it to games that share one.
    fn is_echo(&self, entry: &SourceEntry, release: &Release, field: Field, value: &str) -> bool {
        let Some(known) = release.fields.get(&field) else { return false };
        if !self.has(entry) {
            return false;
        }
        let path = entry.key.strip_prefix(&entry.folder).unwrap_or(&entry.key);
        let mut ours: Vec<String> = known.now_and_before().map(String::from).collect();
        if let Some(version) =
            release.fields.get(&Field::Revision).filter(|_| field == Field::Title)
        {
            let longer = version.now_and_before();
            let longer = longer.flat_map(|v| known.now_and_before().map(|t| with_version(t, v)));
            ours.extend(longer.collect::<Vec<_>>());
        }
        ours.into_iter().any(|ours| {
            let game = ExportGame {
                system: release.system.clone(),
                folder: entry.folder.clone(),
                entry: path.trim_start_matches('/').into(),
                fields: [(field, ours.clone())].into(),
                ..ExportGame::default()
            };
            let shows = |target: &&Target| {
                matches!(kept(target, &game, field), Kept::As(there) if there == value)
            };
            ours == value || self.targets.iter().any(shows)
        })
    }
}
