//! Pictures from the libretro thumbnails for the games in their queue. A game is found by the
//! name that the game database gave its file, and else by its title. Only kinds of picture that
//! a game lacks are fetched, and none twice.
//!
//! The list of a console's pictures is asked once and kept on this computer in `lists`, beside
//! the downloaded game databases: it describes the site, not a vault, so every vault here uses
//! it, and it is asked again when it is a month old or gone. What a game got, and what the site
//! didn't have, is in the vault's catalog, because it names games of the vault.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, SystemTime};

use formats::libretro_thumbnails::{FOLDERS, Found as Match, List, read_list, thumbnail_name};
use formats::model::{Field, MediaType, SourceEntry, SourceMedia};

use super::{LIBRETRO_THUMBNAILS, Online, Outcome, encoded, screenscraper, work_through};
use crate::catalog::files::FileKind;
use crate::catalog::lookups::{FoundPicture, How};
use crate::catalog::questions::{NAME_MATCH, NewQuestion, Proposal};
use crate::catalog::releases::{NewMedia, Release};
use crate::error::IoPath;
use crate::progress::Progress;
use crate::vault::{Vault, media_folder};
use crate::{Error, Result, copy, hash};

#[cfg(test)]
pub(crate) mod tests;

/// The site's own server.
pub const SERVER: &str = "https://thumbnails.libretro.com";

/// How long a list of the site's pictures is used before it is asked again.
const LIST_AGE: Duration = Duration::from_secs(30 * 86_400);

/// How long a picture that the site lists but doesn't give isn't asked for again, in days.
const MISS_DAYS: u32 = 30;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Looks up the games in the queue of the libretro thumbnails at `server`, for pictures of
/// `kinds`, with the lists of its pictures kept in the folder `lists` of this computer. A
/// picture found by the name that the game database gave the game's file by its checksum is
/// linked as an import with Fill gaps links it, and a cover of such a game that has one comes
/// beside it (D-111). One found by a name that only the file or the database by name gave
/// becomes a question that can be answered for the whole console, and one found by its title
/// alone a question of its own, as Check matches asks them (J26.4). Their pictures wait in the
/// cache and go into the vault only on yes, by [`screenscraper::answer`]; a yes never pushes a
/// picture aside. `on_found` gets each picture inside the change that adds it or asks about it,
/// so that a game cut off part-way still has a record of it, and `None` when the game is done,
/// before it leaves the queue.
pub fn find_thumbnails(
    vault: &Vault,
    online: &Online,
    server: &str,
    lists: &Path,
    kinds: &[MediaType],
    progress: &dyn Progress,
    mut on_found: impl FnMut(i64, Option<&FoundPicture>) -> Result<()>,
) -> Result<Outcome> {
    let site = &LIBRETRO_THUMBNAILS;
    let source = vault.catalog.add_source(site.id, None, "")?;
    let mut known: HashMap<(&str, &str), List> = HashMap::new();
    screenscraper::forget_waiting(vault)?;
    let outcome = work_through(&vault.catalog, online, site, progress, |release| {
        let Some(game) = vault.catalog.releases(&[release])?.pop() else { return Ok(()) };
        let consoles = site.ids_of(&game.system);
        // A kind the site gave before, which the person may have taken away. One that was asked
        // about is left out below.
        let records =
            vault.catalog.records(release)?.into_iter().filter(|(from, _)| *from == source);
        let fetched: HashSet<MediaType> =
            records.flat_map(|(_, entry)| entry.media.into_iter().map(|m| m.kind)).collect();
        let had: HashSet<MediaType> = game.media.iter().map(|media| media.kind).collect();
        let (name, by_checksum) = name_of(vault, &game)?;
        let wanted = FOLDERS.into_iter().filter(|(_, kind)| kinds.contains(kind));
        for (folder, kind) in wanted.filter(|(_, kind)| !fetched.contains(kind)) {
            // Only a cover comes beside one that the game has, and only from a sure match.
            if had.contains(&kind) && kind != MediaType::Cover {
                continue;
            }
            // A whole name in any of the console's folders comes before a title in the first.
            let mut best: Option<(&str, String, Match)> = None;
            for &console in &consoles {
                let list = match known.entry((console, folder)) {
                    Entry::Occupied(list) => list.into_mut(),
                    Entry::Vacant(place) => {
                        place.insert(List::new(list_of(online, server, lists, console, folder)?))
                    }
                };
                match list.find(&name) {
                    Some((found, Match::Name)) => {
                        best = Some((console, found.to_string(), Match::Name));
                        break;
                    }
                    Some((found, how)) if best.is_none() => {
                        best = Some((console, found.to_string(), how));
                    }
                    _ => {}
                }
            }
            let Some((console, found, how)) = best else { continue };
            let is_sure = how == Match::Name && by_checksum;
            if had.contains(&kind) && !is_sure {
                continue;
            }
            let picture = format!("{console}/{folder}/{found}.png");
            let subject = format!("{}:{release}:{kind}:{found}", site.id);
            let how_found = match how {
                _ if is_sure => How::SameFile,
                Match::Name => How::SameName,
                Match::Title => How::TitleOnly,
            };
            let name = format!("{found}.png");
            let region = NewMedia::named(0, kind, &name, None).region;
            let mut found_picture = FoundPicture {
                kind,
                how: how_found,
                id: picture.clone(),
                file: None,
                region: region.clone(),
                source: Some(source),
                beside: had.contains(&kind),
                main_before: None,
                question: None,
                earlier: false,
                made_main: false,
            };
            // Asked before, whatever the answer. A yes to a picture that the cache lost takes
            // the question back and queues the game again.
            if !is_sure && let Some(asked) = vault.catalog.asked(&subject)? {
                let picture =
                    FoundPicture { question: Some(asked), earlier: true, ..found_picture };
                on_found(release, Some(&picture))?;
                continue;
            }
            let url = format!("{server}/{}/{folder}/{}.png", encoded(console), encoded(&found));
            let Some(bytes) = fetch(vault, online, &url, &picture)? else { continue };
            // Each game keeps its own record of each picture.
            let folder = format!("{release}/{console}/{folder}");
            let record = SourceEntry {
                key: record_key(release, &picture),
                folder,
                media: vec![SourceMedia {
                    kind,
                    path: url.into(),
                    guessed: false,
                    smaller: false,
                    provided: Some(site.provided(&picture)),
                    region: None,
                }],
                ..SourceEntry::default()
            };
            // The person removed the same picture from the game. It isn't fetched again.
            let sum = hash::sha256_of(&bytes);
            if vault.catalog.removed_contents(release, kind)?.contains(&sum) {
                vault.catalog.keep_record(source, Some(release), &record)?;
                continue;
            }
            if is_sure {
                let file = keep(vault, &game.system, kind, &name, &bytes, progress)?;
                // The same picture as one that the game has brings nothing.
                let same = game.media.iter().any(|media| media.file.id == file);
                vault.catalog.batch(|| {
                    if !same {
                        let media = NewMedia::named(file, kind, &name, Some(source));
                        found_picture.main_before = vault.catalog.main_media(release, kind)?;
                        found_picture.file = Some(file);
                        vault.catalog.add_media(release, &media)?;
                        on_found(release, Some(&found_picture))?;
                    }
                    vault.catalog.keep_record(source, Some(release), &record)
                })?;
                continue;
            }
            // The picture waits outside the vault until the person says yes (D-91).
            let Some(path) = screenscraper::wait(vault, &bytes, kind)? else { continue };
            let group = match how {
                Match::Name => format!("{NAME_MATCH}:{}", game.system),
                Match::Title => format!("{NAME_MATCH}:game-{release}"),
            };
            vault.catalog.batch(|| {
                let (asked, earlier) = vault.catalog.ask_or_find(&NewQuestion {
                    group,
                    subject,
                    release: Some(release),
                    proposal: Proposal::Fetched { path, kind, region, source: Some(source) },
                })?;
                // Belongs to no game until the person says so.
                vault.catalog.keep_record(source, None, &record)?;
                let picture = FoundPicture { question: Some(asked), earlier, ..found_picture };
                on_found(release, Some(&picture))
            })?;
        }
        on_found(release, None)
    });
    screenscraper::forget_waiting(vault)?;
    outcome
}

/// The key of the record that a game keeps of a picture of the site, by the site's name of it.
pub(crate) fn record_key(release: i64, picture: &str) -> String {
    format!("{release}/{}", picture.strip_suffix(".png").unwrap_or(picture))
}

/// The address at which the cover of a game would be asked, to show the person exactly what is
/// sent before they agree. `None` for a console that the site doesn't have.
pub fn cover_request(vault: &Vault, release: i64) -> Result<Option<String>> {
    let Some(game) = vault.catalog.releases(&[release])?.pop() else { return Ok(None) };
    let Some(console) = LIBRETRO_THUMBNAILS.ids_of(&game.system).first().copied() else {
        return Ok(None);
    };
    let (name, _) = name_of(vault, &game)?;
    Ok(Some(format!("{SERVER}/{console}/{}/{}.png", FOLDERS[0].0, thumbnail_name(&name))))
}

/// Fetches the picture at `url`, known to the site as `picture`, unless the site didn't have it
/// before. `None` when the site doesn't give it, which is remembered.
fn fetch(vault: &Vault, online: &Online, url: &str, picture: &str) -> Result<Option<Vec<u8>>> {
    let site = &LIBRETRO_THUMBNAILS;
    if vault.catalog.is_miss(site.id, picture)? {
        return Ok(None);
    }
    let reply = online.get(site, url, &[])?;
    match reply.status {
        200 if reply.body.starts_with(PNG) => Ok(Some(reply.body)),
        // A picture that the list names but that the site doesn't give.
        200 | 404 => {
            vault.catalog.remember_miss(site.id, picture, MISS_DAYS)?;
            Ok(None)
        }
        status => Err(Error::Invalid(format!("{} answered {status} for a picture.", site.name))),
    }
}

/// Puts a picture found by the game database's name into the vault and returns its file.
fn keep(
    vault: &Vault,
    system: &str,
    kind: MediaType,
    name: &str,
    bytes: &[u8],
    progress: &dyn Progress,
) -> Result<i64> {
    let cache = vault.resolve("cache")?;
    fs::create_dir_all(&cache).at(&cache)?;
    let mut fetched = tempfile::NamedTempFile::new_in(&cache).at(&cache)?;
    fetched.write_all(bytes).at(fetched.path())?;
    let sha256 = hash::sha256(fetched.path(), progress)?;
    let wanted = format!("{}/{name}", media_folder(system, kind));
    copy::add(vault, fetched.path(), &sha256, FileKind::Media, &wanted, progress)
}

/// The name to look for, and whether the game database gave it by the file's checksum. Else the
/// file's own name, or the title. The arcade databases name a game by its set, such as `sf2`,
/// and the thumbnails by its description, which is the title that the database gave; an edited
/// title isn't used. The title of an imported library takes its place and may name another set,
/// so it is looked for but proves nothing.
fn name_of(vault: &Vault, game: &Release) -> Result<(String, bool)> {
    if let Some(found) = vault.catalog.matches(&[game.id])?.remove(&game.id) {
        let by_checksum = found.by_checksum();
        if !found.names_a_set() {
            return Ok((found.entry, by_checksum));
        }
        let title = game.fields.get(&Field::Title);
        if let Some((title, name)) = title.and_then(|t| Some((t, t.imported.clone()?))) {
            return Ok((name, by_checksum && title.source.is_none()));
        }
    }
    let file = game.entry().map(|part| Path::new(&part.name));
    let stem = file.and_then(Path::file_stem).map(|stem| stem.to_string_lossy().into_owned());
    Ok((stem.unwrap_or_else(|| game.title().to_string()), false))
}

/// The names of the pictures in one folder of a console: the kept list, or else the site's.
fn list_of(
    online: &Online,
    server: &str,
    lists: &Path,
    console: &str,
    folder: &str,
) -> Result<Vec<String>> {
    let kept = lists.join(thumbnail_name(console)).join(format!("{folder}.txt"));
    let age = fs::metadata(&kept).and_then(|about| about.modified()).ok();
    let age = age.and_then(|modified| SystemTime::now().duration_since(modified).ok());
    if age.is_some_and(|age| age < LIST_AGE) {
        let text = fs::read_to_string(&kept).at(&kept)?;
        return Ok(text.lines().filter(|line| !line.is_empty()).map(String::from).collect());
    }
    let site = &LIBRETRO_THUMBNAILS;
    let reply = online.get(site, &format!("{server}/{}/{folder}/", encoded(console)), &[])?;
    let names = match reply.status {
        200 => {
            let names = read_list(&String::from_utf8_lossy(&reply.body));
            // Such as a page of the server while it is down. Kept, it would hide every picture.
            if names.is_empty() {
                let why = format!("{} listed no picture for {console}.", site.name);
                return Err(Error::Invalid(why));
            }
            names
        }
        // The console has no pictures of this kind.
        404 => Vec::new(),
        status => {
            let why = format!("{} answered {status} for the list of {console}.", site.name);
            return Err(Error::Invalid(why));
        }
    };
    let folder = kept.parent().unwrap_or(lists);
    fs::create_dir_all(folder).at(folder)?;
    let part = kept.with_extension("txt.part");
    let text: String = names.iter().map(|name| format!("{name}\n")).collect();
    fs::write(&part, text).at(&part)?;
    fs::rename(&part, &kept).at(&kept)?;
    Ok(names)
}
