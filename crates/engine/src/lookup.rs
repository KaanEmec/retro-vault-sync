//! Find artwork and details (J22.5): looks up games that the person chose, with the libretro
//! thumbnails online and the game databases on this computer. ScreenScraper is set aside
//! (D-118). A lookup is one at a time and lasts until the next one: it keeps what it found for
//! each game, the person's choices about it, and its Undo.
//!
//! The details come first, from the databases, only for games that they recognised and only
//! where a detail is empty (D-93). A title that differs is offered, never taken by itself. Then
//! the games go through the queue of the thumbnails, which the catalog keeps, so that a lookup
//! that stopped, also when the app closed, goes on where it stopped.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use formats::arcade::has_sets;
use formats::model::{Field, MediaType};
use formats::names;

use crate::catalog::lookups::{Found, FoundField, How, LookupPlan, LookupState, Take};
use crate::online_sources::{LIBRETRO_THUMBNAILS, Online, Outcome, find_thumbnails, screenscraper};
use crate::progress::Progress;
use crate::reference::{Reference, database_details};
use crate::vault::Vault;
use crate::{Error, Result, manage};

#[cfg(test)]
mod tests;

/// Stands for the game databases among the sites of a lookup's results.
pub const DATABASES: &str = "databases";

/// The kinds of picture that a lookup can find: those of the libretro thumbnails.
pub const KINDS: [MediaType; 4] =
    [MediaType::Cover, MediaType::Screenshot, MediaType::TitleScreen, MediaType::Logo];

/// Where a lookup asks.
pub struct Sources<'a> {
    pub online: &'a Online,
    /// The thumbnails' own server, or in tests a pretend one.
    pub server: &'a str,
    /// The kept lists of the thumbnails' pictures on this computer.
    pub lists: &'a Path,
}

/// What the person makes of one thing that a lookup found for a game.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    /// A picture, by the site's name of it.
    Picture { id: String, take: Take },
    /// A detail: the found value, or the game's own.
    Field { field: Field, take: bool },
}

/// Starts a lookup of `plan`. The lookup before can no longer be undone.
pub fn start(vault: &Vault, plan: &LookupPlan) -> Result<i64> {
    vault.catalog.start_lookup(plan)
}

/// Whether the last lookup still has to fill details, with [`fill_details`] before [`run`].
pub fn lacks_details(vault: &Vault) -> Result<bool> {
    let Some(lookup) = vault.catalog.lookup()? else { return Ok(false) };
    let is_open = matches!(lookup.state, LookupState::Running | LookupState::Stopped);
    let is_done = || -> Result<bool> {
        Ok(vault.catalog.found(lookup.id)?.iter().any(|(_, site, _)| site == DATABASES))
    };
    Ok(is_open && lookup.plan.details && !is_done()?)
}

/// Goes on with the last lookup at the sites where it stopped, until every game was asked or a
/// site asks to wait. A stop leaves it running in the catalog, as a closed app does; the window
/// notes the person's own stop.
pub fn run(vault: &Vault, sources: &Sources, progress: &dyn Progress) -> Result<Outcome> {
    let catalog = &vault.catalog;
    let lookup = catalog.lookup()?.ok_or_else(|| Error::Refused("nothing was looked up".into()))?;
    if matches!(lookup.state, LookupState::Finished | LookupState::Undone) {
        return Ok(Outcome::default());
    }
    catalog.set_lookup_state(lookup.id, LookupState::Running)?;
    let plan = &lookup.plan;
    let mut outcome = Outcome::default();
    if plan.sites.iter().any(|site| site == LIBRETRO_THUMBNAILS.id) {
        let (server, lists) = (sources.server, sources.lists);
        outcome = find_thumbnails(vault, sources.online, server, lists, &plan.kinds, progress, {
            |release, picture| {
                let site = LIBRETRO_THUMBNAILS.id;
                catalog.batch(|| {
                    catalog.add_found(lookup.id, release, site, picture)?;
                    match picture {
                        Some(_) => Ok(()),
                        None => catalog.finish_lookup(site, release),
                    }
                })
            }
        })?;
    }
    if outcome.waits_until.is_none() {
        catalog.set_lookup_state(lookup.id, LookupState::Finished)?;
    }
    Ok(outcome)
}

/// Fills the empty details of the last lookup's games that a database recognised, and offers
/// each title that a database names otherwise. All at once: it needs no connection. It is apart
/// from [`run`] so that no database stays open while a site is asked or waited for: Windows
/// neither removes nor replaces an open file.
pub fn fill_details(vault: &Vault, reference: &Reference, progress: &dyn Progress) -> Result<()> {
    let catalog = &vault.catalog;
    let lookup = catalog.lookup()?.ok_or_else(|| Error::Refused("nothing was looked up".into()))?;
    catalog.set_lookup_state(lookup.id, LookupState::Running)?;
    let (lookup, plan) = (lookup.id, &lookup.plan);
    let mut found = database_details::find(catalog, reference, Some(&plan.games), progress)?;
    let matches = catalog.matches(&plan.games)?;
    catalog.batch(|| {
        // Read inside the change: a game that the person deleted meanwhile is left out.
        let games: HashMap<i64, _> =
            catalog.releases(&plan.games)?.into_iter().map(|game| (game.id, game)).collect();
        found.retain(|found| games.contains_key(&found.release));
        let filled: HashSet<(Field, i64)> = (catalog.fill_found(&found)?.into_iter())
            .flat_map(|(field, releases)| releases.into_iter().map(move |r| (field, r)))
            .collect();
        let mut by_game: HashMap<i64, Vec<_>> = HashMap::new();
        for one in &found {
            by_game.entry(one.release).or_default().push(one);
        }
        for &release in &plan.games {
            let Some(game) = games.get(&release) else { continue };
            let matched = matches.get(&release).filter(|found| found.algo != "name");
            let mut fields: Vec<FoundField> = (by_game.get(&release).into_iter().flatten())
                .filter(|found| filled.contains(&(found.field, release)))
                .filter_map(|found| {
                    let (by, value) = found.values.first()?.clone();
                    let before = Some(Default::default());
                    Some(FoundField { field: found.field, value, by, gap: true, before })
                })
                .collect();
            // An arcade entry is a set name, which names no title.
            if let Some(matched) = matched.filter(|_| !has_sets(&game.system)) {
                let mut entry = names::parse(&format!("{}.rom", matched.entry), false).fields();
                let title = entry.remove(&Field::Title).unwrap_or_default();
                let is_wanted = !title.is_empty() && game.title() != title;
                if is_wanted && !catalog.is_removed_value(release, Field::Title, &title)? {
                    let (value, by) = (title, matched.database.clone());
                    fields.push(FoundField {
                        field: Field::Title,
                        value,
                        by,
                        gap: false,
                        before: None,
                    });
                }
            }
            let how = match matched {
                Some(matched) if matched.by_checksum() => Some(How::SameFile),
                Some(_) => Some(How::Known),
                None => (!fields.is_empty()).then_some(How::Known),
            };
            catalog.keep_found(
                lookup,
                release,
                DATABASES,
                &Found { how, fields, ..Found::default() },
            )?;
        }
        Ok(())
    })
}

/// Carries out the person's choice about what the last lookup found for a game.
pub fn choose(vault: &Vault, release: i64, choice: &Choice) -> Result<()> {
    let catalog = &vault.catalog;
    let lookup = catalog.lookup()?.filter(|lookup| lookup.state != LookupState::Undone);
    let gone = || Error::Refused("this lookup can no longer be changed".into());
    let lookup = lookup.ok_or_else(gone)?;
    catalog.batch(|| {
        for (site, mut found) in catalog.found_for(lookup.id, release)? {
            match choice {
                Choice::Picture { id, take } => {
                    if let Some(picture) = found.pictures.iter_mut().find(|p| p.id == *id) {
                        catalog.place_found(release, picture, *take)?;
                        picture.made_main = *take == Take::Main && picture.beside;
                        catalog.keep_found(lookup.id, release, &site, &found)?;
                    }
                }
                Choice::Field { field, take } => {
                    let Some(one) = found.fields.iter_mut().find(|f| f.field == *field) else {
                        continue;
                    };
                    one.before = catalog.take_found_field(release, one, *take)?;
                    catalog.keep_found(lookup.id, release, &site, &found)?;
                }
            }
        }
        Ok(())
    })
}

/// Takes back everything that the last lookup brought, and puts the pictures that nothing uses
/// then into the computer's bin. "Not the same" stays remembered.
pub fn undo(vault: &Vault) -> Result<()> {
    let catalog = &vault.catalog;
    let lookup = catalog.lookup()?.filter(|lookup| lookup.state != LookupState::Undone);
    let lookup = lookup.ok_or_else(|| Error::Refused("this lookup was undone".into()))?;
    for site in &lookup.plan.sites {
        for release in catalog.queued_lookups(site)? {
            catalog.finish_lookup(site, release)?;
        }
    }
    let files = catalog.undo_lookup(lookup.id)?;
    screenscraper::forget_waiting(vault)?;
    // Without a bin, or while a copy runs, they stay in the vault unused, which loses nothing.
    let _ = manage::remove_unused(vault, &files);
    Ok(())
}
