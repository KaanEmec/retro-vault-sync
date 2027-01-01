//! Skyscraper's cache, `~/.skyscraper/cache/<platform>/`: what its sites said about games, kept
//! by the SHA-1 of a game file or of its name, with the site and the time of every value. It
//! holds no game file, so its games can only bring media and details to games of the vault.
//!
//! The format is described in `files/retro-gaming/providers.md`, "Reading the Skyscraper cache".

use super::{ReadError, folders_in, note, read_file};
use crate::detect::Found;
use crate::gamelist::{players, release_date, xml};
use crate::model::{
    Field, MediaType, OtherValue, Provided, SourceEntry, SourceLibrary, SourceMedia, SourceSystem,
    utc,
};
use crate::systems;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::{Component, Path};

#[cfg(test)]
mod tests;

pub const PRODUCT: &str = "skyscraper-cache";

/// One value of `db.xml`: what one source said about one kind of thing of one game.
#[derive(Debug, Clone, PartialEq)]
pub struct Resource {
    /// SHA-1 of the game file, or of its name, in hex.
    pub id: String,
    /// `title`, `description`, `cover` and so on.
    pub kind: String,
    /// The site or tool, such as `screenscraper`, or `user` for an edit in Skyscraper itself.
    pub source: String,
    /// Milliseconds since 1970, when it was added. `None` when the number can't be read.
    pub time: Option<u64>,
    /// The text, or for media the path of its file in the platform's folder.
    pub value: String,
}

/// Kinds whose files are media, with the vault's kind.
const MEDIA: [(&str, MediaType); 9] = [
    ("cover", MediaType::Cover),
    ("screenshot", MediaType::Screenshot),
    ("wheel", MediaType::Logo),
    ("marquee", MediaType::Marquee),
    ("texture", MediaType::PhysicalMedia),
    ("video", MediaType::Video),
    ("manual", MediaType::Manual),
    ("fanart", MediaType::Fanart),
    ("backcover", MediaType::BackCover),
];

/// Pictures that `cacheResize`, on unless switched off, makes 800 pixels at most.
const MAY_SHRINK: [&str; 5] = ["cover", "screenshot", "wheel", "marquee", "texture"];

/// Whether Skyscraper may have made the pictures of this kind smaller (D-102).
pub fn may_shrink(kind: MediaType) -> bool {
    MEDIA.iter().any(|(name, of)| *of == kind && MAY_SHRINK.contains(name))
}

/// Reads the cache of one platform, or of all platforms in the folder that holds them. It never
/// writes, and it opens no connection.
pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let root = &found.root;
    let platforms: Vec<(String, std::path::PathBuf)> = match root.join("db.xml").is_file() {
        true => vec![(name_of(root), root.clone())],
        false => folders_in(root).into_iter().filter(|(_, p)| p.join("db.xml").is_file()).collect(),
    };
    if platforms.is_empty() {
        let problem = "there is no db.xml of Skyscraper here".to_string();
        return Err(ReadError::Unreadable { path: root.clone(), problem });
    }
    let mut library = SourceLibrary { product: found.product.clone(), ..SourceLibrary::default() };
    for (folder, path) in platforms {
        let system = systems::find(&folder).map(|system| system.id.to_string());
        let platform = SourceSystem { folder, path, system };
        match resources(&platform.path) {
            Ok(found) => library.unfiled.extend(entries(&platform, found)),
            Err(problem) => library.notes.push(note("broken-list", &platform.path, problem)),
        }
        library.systems.push(platform);
    }
    Ok(library)
}

/// The values of `db.xml` that Skyscraper itself would use: one without an id, a kind or a time
/// is left out, and so is media whose file is gone or outside the platform's folder.
pub fn resources(platform: &Path) -> Result<Vec<Resource>, String> {
    let bytes = read_file(&platform.join("db.xml"))?;
    let text = String::from_utf8_lossy(&bytes);
    let elements = xml::elements(&text).map_err(|e| e.to_string())?;
    let all = elements.iter().filter(|top| top.name == "resources").flat_map(|top| &top.children);
    let mut found = Vec::new();
    for element in all.filter(|element| element.name == "resource") {
        let attribute = |name: &str| {
            let found = element.attributes.iter().find(|(key, _)| key == name);
            found.map(|(_, value)| value.clone())
        };
        // `sha1` is the name of the id in old caches.
        let (Some(id), Some(kind), Some(time)) = (
            attribute("sha1").or_else(|| attribute("id")),
            attribute("type"),
            attribute("timestamp"),
        ) else {
            continue;
        };
        let value = xml::decode(&text[element.inner.clone()]);
        if is_media(&kind) && !(is_inside(&value) && platform.join(&value).is_file()) {
            continue;
        }
        let source = attribute("source").unwrap_or_else(|| "generic".into());
        found.push(Resource { id, kind, source, time: time.trim().parse().ok(), value });
    }
    Ok(found)
}

/// The order of sources by kind, from `priorities.xml`. `user` always goes first.
pub fn priorities(platform: &Path) -> HashMap<String, Vec<String>> {
    let mut order = HashMap::new();
    let Ok(bytes) = read_file(&platform.join("priorities.xml")) else { return order };
    let text = String::from_utf8_lossy(&bytes);
    let Ok(elements) = xml::elements(&text) else { return order };
    let orders = elements.iter().flat_map(|top| &top.children).filter(|e| e.name == "order");
    for element in orders {
        let Some((_, kind)) = element.attributes.iter().find(|(key, _)| key == "type") else {
            continue;
        };
        let sources = element.children.iter().filter(|child| child.name == "source");
        let sources: Vec<String> =
            sources.map(|source| xml::decode(&text[source.inner.clone()]).trim().into()).collect();
        // The first order of a kind counts.
        if !sources.is_empty() && !order.contains_key(kind) {
            order.insert(kind.clone(), [vec!["user".to_string()], sources].concat());
        }
    }
    order
}

/// The paths that `quickid.xml` names for each id, sorted.
pub fn quick_ids(platform: &Path) -> HashMap<String, Vec<String>> {
    let mut paths: HashMap<String, Vec<String>> = HashMap::new();
    let Ok(bytes) = read_file(&platform.join("quickid.xml")) else { return paths };
    let text = String::from_utf8_lossy(&bytes);
    let Ok(elements) = xml::elements(&text) else { return paths };
    for element in elements.iter().flat_map(|top| &top.children).filter(|e| e.name == "quickid") {
        let attribute = |name: &str| element.attributes.iter().find(|(key, _)| key == name);
        if let (Some((_, path)), Some((_, id))) = (attribute("filepath"), attribute("id")) {
            paths.entry(id.clone()).or_default().push(path.clone());
        }
    }
    paths.values_mut().for_each(|paths| paths.sort());
    paths
}

/// One entry per game, with the value of each kind that Skyscraper would choose: the first
/// source in `priorities.xml`, or else the newest. The other sites' values come beside it as
/// alternatives (D-101).
fn entries(platform: &SourceSystem, all: Vec<Resource>) -> Vec<SourceEntry> {
    let order = priorities(&platform.path);
    let paths = quick_ids(&platform.path);
    let mut games: Vec<(String, Vec<Resource>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for resource in all {
        let index = *at.entry(resource.id.clone()).or_insert_with(|| {
            games.push((resource.id.clone(), Vec::new()));
            games.len() - 1
        });
        games[index].1.push(resource);
    }
    let mut entries = Vec::new();
    for (id, resources) in games {
        let mut kinds: Vec<&str> = resources.iter().map(|r| r.kind.as_str()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let chosen: Vec<&Resource> =
            kinds.iter().filter_map(|kind| choose(&resources, kind, &order)).collect();
        let rom = paths.get(&id).and_then(|paths| paths.first()).map(|path| file_name(path));
        let title = chosen.iter().find(|r| r.kind == "title").map(|r| r.value.trim());
        // The engine finds games of the vault by the title in this name, so a title such as
        // `AC/DC` keeps all of it.
        let name = rom.or(title).filter(|name| !name.is_empty()).unwrap_or(&id);
        let name = name.replace(['/', '\\'], "-");
        let mut entry = SourceEntry {
            key: format!("{}/{id}", platform.folder),
            folder: platform.folder.clone(),
            path: platform.path.join(&name),
            sha1: rom.filter(|rom| is_content_id(&id, rom)).map(|_| id.to_lowercase()),
            ..SourceEntry::default()
        };
        for resource in &chosen {
            add(&mut entry, platform, resource);
        }
        let others = resources.iter().filter(|r| !chosen.iter().any(|c| std::ptr::eq(*c, *r)));
        for resource in others {
            add_other(&mut entry, platform, resource);
        }
        // Only a site's name of the console, say.
        if !entry.fields.is_empty() || !entry.media.is_empty() {
            entries.push(entry);
        }
    }
    entries
}

/// The value of a kind that Skyscraper would use.
fn choose<'a>(
    resources: &'a [Resource],
    kind: &str,
    order: &HashMap<String, Vec<String>>,
) -> Option<&'a Resource> {
    let of_kind = || resources.iter().filter(move |r| r.kind == kind);
    let ranked = order.get(kind).into_iter().flatten();
    let first = ranked.filter_map(|source| of_kind().find(|r| r.source == *source)).next();
    // Of two at the same time, the later one in the file wins, as in Skyscraper.
    first.or_else(|| of_kind().max_by_key(|r| r.time.unwrap_or(0)))
}

fn add(entry: &mut SourceEntry, platform: &SourceSystem, resource: &Resource) {
    if let Some(media) = media(platform, resource) {
        entry.media.push(media);
        return;
    }
    let Some((field, value)) = detail(resource) else { return };
    let raw = resource.value.trim();
    if value != raw {
        entry.raw.insert(field, raw.to_string());
    }
    entry.fields.insert(field, value);
    entry.provided.insert(field, provided(resource));
}

/// A value that Skyscraper wouldn't use. One that says the same as another is left out.
fn add_other(entry: &mut SourceEntry, platform: &SourceSystem, resource: &Resource) {
    if let Some(media) = media(platform, resource) {
        entry.alternatives.media.push(media);
        return;
    }
    let Some((field, value)) = detail(resource) else { return };
    let others = &mut entry.alternatives.fields;
    let is_known = entry.fields.get(&field) == Some(&value)
        || others.iter().any(|other| other.field == field && other.value == value);
    if !is_known {
        others.push(OtherValue { field, value, provided: provided(resource) });
    }
}

fn provided(resource: &Resource) -> Provided {
    Provided { by: resource.source.clone(), at: resource.time.map(utc), ..Provided::default() }
}

fn media(platform: &SourceSystem, resource: &Resource) -> Option<SourceMedia> {
    let (_, kind) = MEDIA.iter().find(|(name, _)| *name == resource.kind)?;
    Some(SourceMedia {
        kind: *kind,
        path: platform.path.join(&resource.value),
        guessed: false,
        smaller: MAY_SHRINK.contains(&resource.kind.as_str()),
        provided: Some(provided(resource)),
        region: None,
    })
}

/// The detail that a value is, converted as the vault keeps it.
fn detail(resource: &Resource) -> Option<(Field, String)> {
    let raw = resource.value.trim();
    let (field, value) = match resource.kind.as_str() {
        "title" => (Field::Title, Some(raw.to_string())),
        "description" => (Field::Description, Some(raw.to_string())),
        "developer" => (Field::Developer, Some(raw.to_string())),
        "publisher" => (Field::Publisher, Some(raw.to_string())),
        "ages" => (Field::AgeRating, Some(raw.to_string())),
        "players" => (Field::Players, players(raw)),
        "releasedate" => (Field::ReleaseDate, date(raw)),
        "rating" => (Field::Rating, rating(raw)),
        "tags" => (Field::Genre, Some(genres(raw))),
        // `platform` is the site's name for the console, which the folder says already.
        _ => return None,
    };
    Some((field, value.filter(|value| !value.is_empty())?))
}

fn is_media(kind: &str) -> bool {
    MEDIA.iter().any(|(name, _)| *name == kind)
}

/// A path below the platform's folder: no root, drive or `..`.
fn is_inside(value: &str) -> bool {
    let path = Path::new(value);
    path.components().next().is_some()
        && path.components().all(|part| matches!(part, Component::Normal(_)))
}

/// Whether the id is the SHA-1 of the file's bytes. Skyscraper takes that of the name for scripts,
/// archives, cue sheets, empty files and files over 50 MiB, so without the name from
/// `quickid.xml` it can't be told, and the id is no checksum.
fn is_content_id(id: &str, name: &str) -> bool {
    let is_sha1 = id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit());
    is_sha1 && format!("{:x}", Sha1::digest(name)) != id.to_lowercase()
}

/// `1994`, `1994-03` or `1994-03-01`, as sites give dates, or `19940301`. A date such as
/// `1994-3-1` is left out, as its digits can't be told apart.
pub(crate) fn date(raw: &str) -> Option<String> {
    let dashed = matches!(raw.len(), 4 | 7 | 10)
        && (raw.bytes().enumerate()).all(|(at, b)| (b == b'-') == (at == 4 || at == 7));
    (dashed || raw.len() == 8).then(|| release_date(&raw.replace('-', "")))?
}

/// `Action, Platform` as `Action; Platform`.
fn genres(raw: &str) -> String {
    let all = raw.split(',').map(str::trim).filter(|genre| !genre.is_empty());
    all.collect::<Vec<_>>().join("; ")
}

fn rating(raw: &str) -> Option<String> {
    let rating: f64 = raw.parse().ok()?;
    (0.0..=1.0).contains(&rating).then(|| rating.to_string())
}

/// The name of a file from another computer: `C:\Games\Orbit.sfc` or `/home/pi/Orbit.sfc`.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn name_of(folder: &Path) -> String {
    folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}
