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

use formats::libretro_thumbnails::{FOLDERS, Found, List, read_list, thumbnail_name};
use formats::model::{Field, MediaType, SourceEntry, SourceMedia};

use super::{LIBRETRO_THUMBNAILS, Online, Outcome, encoded, work_through};
use crate::catalog::files::FileKind;
use crate::catalog::questions::{NewQuestion, Proposal};
use crate::catalog::releases::{NewMedia, Release};
use crate::error::IoPath;
use crate::import::enrich::link_found;
use crate::progress::Progress;
use crate::vault::{Vault, media_folder};
use crate::{Error, Result, copy, hash};

#[cfg(test)]
mod tests;

/// The site's own server.
pub const SERVER: &str = "https://thumbnails.libretro.com";

/// How long a list of the site's pictures is used before it is asked again.
const LIST_AGE: Duration = Duration::from_secs(30 * 86_400);

/// How long a picture that the site lists but doesn't give isn't asked for again, in days.
const MISS_DAYS: u32 = 30;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Looks up the games in the queue of the libretro thumbnails at `server`, with the lists of
/// its pictures kept in the folder `lists` of this computer. A picture found by the name that
/// the game database gave the game's file from its content is linked as an import with Fill
/// gaps links it. One found by a name that only the file or the database by name gave becomes
/// a question that can be answered for the whole console, and one found by its title alone a
/// question of its own, as Check matches asks them (J26.4).
pub fn find_thumbnails(
    vault: &Vault,
    online: &Online,
    server: &str,
    lists: &Path,
    progress: &dyn Progress,
) -> Result<Outcome> {
    let site = &LIBRETRO_THUMBNAILS;
    let source = vault.catalog.add_source(site.id, None, "")?;
    let mut known: HashMap<(&str, &str), List> = HashMap::new();
    work_through(&vault.catalog, online, site, progress, |release| {
        let Some(game) = vault.catalog.releases(&[release])?.pop() else { return Ok(()) };
        let consoles = site.ids_of(&game.system);
        let records = vault.catalog.records(release)?.into_iter();
        let mut records: Vec<SourceEntry> =
            records.filter(|(from, _)| *from == source).map(|(_, entry)| entry).collect();
        // A kind the game has, or one the site gave it before, which the person may have taken
        // away or refused.
        let had: HashSet<MediaType> = game.media.iter().map(|media| media.kind).collect();
        let fetched = records.iter().flat_map(|entry| entry.media.iter().map(|m| m.kind));
        let had: HashSet<MediaType> = had.into_iter().chain(fetched).collect();
        let (name, by_content) = name_of(vault, &game)?;
        for (folder, kind) in FOLDERS.into_iter().filter(|(_, kind)| !had.contains(kind)) {
            // A whole name in any of the console's folders comes before a title in the first.
            let mut best: Option<(&str, String, Found)> = None;
            for &console in &consoles {
                let list = match known.entry((console, folder)) {
                    Entry::Occupied(list) => list.into_mut(),
                    Entry::Vacant(place) => {
                        place.insert(List::new(list_of(online, server, lists, console, folder)?))
                    }
                };
                match list.find(&name) {
                    Some((found, Found::Name)) => {
                        best = Some((console, found.to_string(), Found::Name));
                        break;
                    }
                    Some((found, how)) if best.is_none() => {
                        best = Some((console, found.to_string(), how));
                    }
                    _ => {}
                }
            }
            let Some((console, found, how)) = best else { continue };
            let picture = format!("{console}/{folder}/{found}.png");
            let url = format!("{server}/{}/{folder}/{}.png", encoded(console), encoded(&found));
            let Some(file) = fetch(vault, online, &url, &picture, &game.system, kind, progress)?
            else {
                continue;
            };
            let media = NewMedia::named(file, kind, &format!("{found}.png"), Some(source));
            match how {
                Found::Name if by_content => link_found(&vault.catalog, &game, &[media])?,
                _ => ask(vault, &game, media, how, &found)?,
            }
            // Two games can find one picture, and each keeps its own record of it.
            let folder = format!("{release}/{console}");
            let key = format!("{folder}/{found}");
            let at = match records.iter().position(|entry| entry.key == key) {
                Some(at) => at,
                None => {
                    records.push(SourceEntry { key, folder, ..SourceEntry::default() });
                    records.len() - 1
                }
            };
            records[at].media.push(SourceMedia {
                kind,
                path: url.into(),
                guessed: false,
                smaller: false,
                provided: Some(site.provided(&picture)),
            });
            vault.catalog.keep_record(source, Some(release), &records[at])?;
        }
        Ok(())
    })
}

/// Fetches the picture at `url`, known to the site as `picture`, into the vault, unless the site
/// didn't have it before. Returns its file, or `None` when the site doesn't give it, which is
/// remembered.
fn fetch(
    vault: &Vault,
    online: &Online,
    url: &str,
    picture: &str,
    system: &str,
    kind: MediaType,
    progress: &dyn Progress,
) -> Result<Option<i64>> {
    let site = &LIBRETRO_THUMBNAILS;
    if vault.catalog.is_miss(site.id, picture)? {
        return Ok(None);
    }
    let reply = online.get(site, url, &[])?;
    match reply.status {
        200 if reply.body.starts_with(PNG) => {
            let name = picture.rsplit('/').next().unwrap_or(picture);
            let cache = vault.resolve("cache")?;
            fs::create_dir_all(&cache).at(&cache)?;
            let mut fetched = tempfile::NamedTempFile::new_in(&cache).at(&cache)?;
            fetched.write_all(&reply.body).at(fetched.path())?;
            let sha256 = hash::sha256(fetched.path(), progress)?;
            let wanted = format!("{}/{name}", media_folder(system, kind));
            copy::add(vault, fetched.path(), &sha256, FileKind::Media, &wanted, progress).map(Some)
        }
        // A picture that the list names but that the site doesn't give.
        200 | 404 => {
            vault.catalog.remember_miss(site.id, picture, MISS_DAYS)?;
            Ok(None)
        }
        status => Err(Error::Invalid(format!("{} answered {status} for a picture.", site.name))),
    }
}

/// The name to look for, and whether the game database gave it from the file's content: its
/// checksum or serial. Else the file's own name, or the title. The arcade databases name a game
/// by its set, such as `sf2`, and the thumbnails by its description, which is the title that
/// the database gave; an edited title isn't used.
fn name_of(vault: &Vault, game: &Release) -> Result<(String, bool)> {
    if let Some(found) = vault.catalog.matches(&[game.id])?.remove(&game.id) {
        let by_content = found.algo != "name";
        if !matches!(found.database.as_str(), "arcade" | "mame") {
            return Ok((found.entry, by_content));
        }
        let title = game.fields.get(&Field::Title).and_then(|title| title.imported.clone());
        if let Some(description) = title {
            return Ok((description, by_content));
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

/// Asks whether a picture found by a name alone belongs to the game. One found by the whole
/// name can be answered together with the others of the console, one by the title only alone.
fn ask(vault: &Vault, game: &Release, media: NewMedia, how: Found, found: &str) -> Result<()> {
    let site = LIBRETRO_THUMBNAILS.id;
    let kind = media.kind;
    let group = match how {
        Found::Name => format!("media:{kind}:{site}:{}", game.system),
        Found::Title => format!("media:{kind}:{site}:game-{}", game.id),
    };
    vault.catalog.ask(&NewQuestion {
        group,
        subject: format!("{site}:{}:{kind}:{found}", game.id),
        release: Some(game.id),
        proposal: Proposal::Media(media),
    })?;
    Ok(())
}
