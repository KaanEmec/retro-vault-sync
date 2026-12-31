//! Reads the chosen games from the catalog, once and in batches.

use super::layout::{self, Placed, is_exported};
use super::media::{Choice, choose};
use super::report::Losses;
use super::{PlannedGame, Reason, Request, Scope};
use crate::Result;
use crate::catalog::Catalog;
use crate::catalog::files::{Status, StoredFile};
use crate::catalog::releases::{Part, Release, ReleaseKind, Role};
use crate::catalog::sources::Origin;
use crate::progress::Progress;
use formats::arcade;
use formats::model::{ExportGame, Field, Fields};
use formats::players::{self, Answer};
use formats::rules::Target;
use formats::systems::{Folder, FolderSet};
use std::collections::HashSet;

const BATCH: usize = 1000;

/// One game with the files that belong to it, before its names at the destination are known.
pub(super) struct Draft {
    pub game: PlannedGame,
    pub folder: Option<&'static Folder>,
    pub region: String,
    pub placed: Placed,
    /// It lay deeper in folders than the target looks.
    pub is_flattened: bool,
    /// The launcher has the game in another place, so its files aren't copied.
    pub starts_elsewhere: bool,
    /// Names are part of how the game works.
    pub locked: bool,
    /// Name and file of every part, as in `Release::parts`.
    pub parts: Vec<(String, Option<StoredFile>)>,
    /// Updates and add-ons.
    pub apart: Vec<StoredFile>,
    pub choices: Vec<Choice>,
    /// Media that would go along if the person hadn't left out its kind.
    pub left_out: Vec<Choice>,
}

impl Draft {
    /// Whether its files are copied.
    pub fn goes_along(&self) -> bool {
        self.game.excluded.is_none() && !self.starts_elsewhere
    }

    /// The catalog's file that is launched. A folder and a new playlist have none.
    pub fn entry_file(&self) -> Option<&StoredFile> {
        let (index, _) = self.placed.files.iter().find(|(_, path)| *path == self.placed.entry)?;
        self.parts[*index].1.as_ref()
    }
}

pub(super) fn gather(
    catalog: &Catalog,
    request: &Request,
    target: &Target,
    folders: &'static FolderSet,
    progress: &dyn Progress,
) -> Result<(Vec<Draft>, Losses)> {
    let mut drafts = Vec::new();
    let mut losses = Losses::default();
    let ids = chosen(catalog, &request.scope)?;
    let total = ids.len() as u64;
    let mut seen: HashSet<i64> = ids.iter().copied().collect();
    let mut add = |ids: &[i64], drafts: &mut Vec<Draft>| -> Result<()> {
        for batch in ids.chunks(BATCH) {
            progress.check()?;
            progress.report("reading", drafts.len() as u64, total, "");
            let mut origins = catalog.origins(batch)?;
            for release in catalog.releases(batch)? {
                // Its game isn't in the vault.
                if release.kind != ReleaseKind::Orphan {
                    let origin = origins.remove(&release.id).unwrap_or_default();
                    drafts.push(draft(request, target, folders, &release, &origin, &mut losses));
                }
            }
        }
        Ok(())
    };
    add(&ids, &mut drafts)?;
    // The BIOS and device sets that single arcade games may need.
    let systems: HashSet<&str> = drafts.iter().map(|draft| draft.game.system.as_str()).collect();
    let mut systems: Vec<String> = systems.into_iter().map(String::from).collect();
    systems.sort();
    let mut needed = catalog.releases_in(&systems, true)?;
    needed.retain(|id| seen.insert(*id));
    add(&needed, &mut drafts)?;
    Ok((drafts, losses))
}

fn chosen(catalog: &Catalog, scope: &Scope) -> Result<Vec<i64>> {
    let mut ids = catalog.releases_in(&scope.systems, false)?;
    let mut seen: HashSet<i64> = scope.removed.iter().copied().collect();
    ids.retain(|id| seen.insert(*id));
    ids.extend(scope.added.iter().filter(|id| seen.insert(**id)));
    Ok(ids)
}

fn draft(
    request: &Request,
    target: &Target,
    folders: &'static FolderSet,
    release: &Release,
    origin: &Origin,
    losses: &mut Losses,
) -> Draft {
    let folder = folders.for_system(&release.system);
    let with_playlists = folder.is_some_and(|folder| shows_playlists(target, folder, release));
    let mut placed = layout::place(release, target.roms.discs, with_playlists);
    let had = layout::subfolder(target, release, &origin.folder);
    let kept = layout::reachable(target, &had, &placed.entry);
    placed.move_into(kept);
    let is_flattened = kept != had;
    let excluded = match folder {
        None => Some(Reason::NoConsole),
        Some(_) => missing_part(release),
    };
    let choices = choose(target, release, &request.without);
    let mut left_out = choose(target, release, &[]);
    left_out.retain(|choice| request.without.contains(&choice.kind));
    let listed = ExportGame {
        system: release.system.clone(),
        folder: folder.map_or("", |folder| folder.name).into(),
        entry: placed.entry.clone(),
        fields: fields(release),
        ..ExportGame::default()
    };
    if excluded.is_none() && release.kind != ReleaseKind::Needed {
        losses.add(target, release, &listed, &choices, &request.without);
        losses.add_unknown(release, &origin.unknown);
    }
    let apart = release.parts.iter().filter(|part| !is_exported(part));
    Draft {
        game: PlannedGame {
            release: release.id,
            title: release.title().into(),
            system: release.system.clone(),
            folder: folder.map(|folder| folder.name.into()),
            excluded,
            is_new: false,
            needed: release.kind == ReleaseKind::Needed,
            listed,
            hidden: Vec::new(),
            added_at: release.added_at.clone(),
            shared: Vec::new(),
        },
        folder,
        region: release.shown(Field::Region).unwrap_or_default().into(),
        locked: placed.locked || has_fixed_names(release),
        placed,
        is_flattened,
        starts_elsewhere: false,
        apart: apart.filter_map(|part| part.file.clone()).collect(),
        parts: release.parts.iter().map(|part| (part.name.clone(), part.file.clone())).collect(),
        choices,
        left_out,
    }
}

/// An absent value leaves the destination's own alone. A cleared one clears it there.
fn fields(release: &Release) -> Fields {
    let shown = release.fields.iter().filter_map(|(&field, value)| {
        let text = value.shown().or(value.cleared.then_some(""))?;
        Some((field, text.to_string()))
    });
    shown.collect()
}

/// Whether discs without a playlist can get one.
fn shows_playlists(target: &Target, folder: &Folder, release: &Release) -> bool {
    let refuses = || {
        let emulator = players::emulator_id(&release.system, folder.default_emulator);
        let opens = |id| players::opens(&target.product, &release.system, id, "m3u");
        emulator.is_some_and(|id| opens(id) == Answer::No)
    };
    folder.accepts("m3u") && !refuses()
}

fn missing_part(release: &Release) -> Option<Reason> {
    let is_there =
        |part: &Part| part.file.as_ref().is_some_and(|file| file.status != Status::Missing);
    if !release.parts.iter().any(is_exported) {
        return Some(Reason::MissingFile { name: release.title().into() });
    }
    // The game starts without a sidecar, such as a text file.
    let needed = release.parts.iter().filter(|part| part.role != Role::Sidecar);
    let missing = needed.filter(|part| is_exported(part)).find(|part| !is_there(part))?;
    Some(Reason::MissingFile { name: missing.name.clone() })
}

/// Arcade sets, ScummVM games and MSU-1 music are found by their exact names.
fn has_fixed_names(release: &Release) -> bool {
    let is_music = |part: &Part| {
        let name = part.name.to_lowercase();
        name.ends_with(".msu") || name.ends_with(".pcm")
    };
    release.system == "scummvm"
        || arcade::has_sets(&release.system)
        || release.parts.iter().any(is_music)
}
