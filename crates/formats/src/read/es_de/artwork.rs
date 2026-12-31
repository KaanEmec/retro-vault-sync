//! ES-DE finds artwork by name alone: `covers/Sea/Voyage.png` belongs to `Sea/Voyage.chd`.

use super::super::{children, files_in, folders_in, note};
use crate::model::{MediaType, SourceEntry, SourceLibrary, SourceMedia, SourceSystem};
use crate::paths::extension;
use crate::rules;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

/// Deepest subfolder that is read. It also ends loops of links.
const MAX_DEPTH: usize = 12;

/// Media by the name of their game: its path in the console folder, without the file type.
pub(super) type Artwork = BTreeMap<String, Vec<SourceMedia>>;

/// Everything below `<artwork>/<console>`.
pub(super) fn read(folder: &Path) -> Artwork {
    let mut artwork = Artwork::new();
    for (kind, formats, path) in kinds(folder) {
        let mut files = Vec::new();
        walk(&path, "", 0, &mut files);
        // ES-DE shows the first type it finds, PNG before JPG.
        let rank = |file: &(String, PathBuf)| {
            let extension = file.1.extension().unwrap_or_default().to_string_lossy();
            formats.iter().position(|format| extension.eq_ignore_ascii_case(format))
        };
        files.retain(|file| rank(file).is_some());
        files.sort_by_key(rank);
        for (name, path) in files {
            let media = SourceMedia {
                kind,
                path,
                guessed: false,
                smaller: false,
                provided: None,
                region: None,
            };
            artwork.entry(without_type(&name).nfc().collect()).or_default().push(media);
        }
    }
    artwork
}

/// The artwork folders of a console with what they show, as the rule files describe them.
fn kinds(folder: &Path) -> Vec<(MediaType, Vec<String>, PathBuf)> {
    let slots = rules::get("es-de-linux").map(|target| target.media.as_slice()).unwrap_or_default();
    let mut kinds = Vec::new();
    for slot in slots {
        kinds.push((slot.from[0], slot.formats.clone(), folder.join(&slot.name)));
    }
    // A folder for the person's own use, which ES-DE never fills.
    let pictures = ["png", "jpg", "webp"].map(String::from).to_vec();
    kinds.push((MediaType::Other, pictures, folder.join("custom")));
    kinds
}

fn walk(folder: &Path, inside: &str, depth: usize, files: &mut Vec<(String, PathBuf)>) {
    if depth > MAX_DEPTH {
        return;
    }
    files
        .extend(files_in(folder).into_iter().map(|(name, path)| (format!("{inside}{name}"), path)));
    for (name, path) in folders_in(folder) {
        walk(&path, &format!("{inside}{name}/"), depth + 1, files);
    }
}

fn without_type(name: &str) -> &str {
    let start = name.rfind('/').map_or(0, |slash| slash + 1);
    match name[start..].rfind('.') {
        Some(dot) if dot > 0 => &name[..start + dot],
        _ => name,
    }
}

/// The name of a listed game's artwork.
pub(super) fn name_of(entry: &SourceEntry) -> String {
    let name = entry.key.strip_prefix(&entry.folder).unwrap_or(&entry.key).trim_start_matches('/');
    // A folder that stands for a game keeps its type: `covers/Orbit.m3u.png`.
    let name = if entry.path.is_dir() { name } else { without_type(name) };
    name.nfc().collect()
}

/// Artwork that is left belongs to games no list mentions. ES-DE shows it all the same.
pub(super) fn attach_unlisted(
    system: &SourceSystem,
    artwork: Artwork,
    library: &mut SourceLibrary,
) {
    let mut folders: HashMap<PathBuf, Vec<(String, PathBuf)>> = HashMap::new();
    let mut lost = 0;
    for (name, media) in artwork {
        let (inside, stem) = match name.rsplit_once('/') {
            Some((inside, stem)) => (format!("{inside}/"), stem),
            None => (String::new(), name.as_str()),
        };
        let folder = system.path.join(&inside);
        let files = folders.entry(folder).or_insert_with_key(|folder| children(folder).collect());
        let fits = |file: &&(String, PathBuf)| {
            let file_name: String = file.0.nfc().collect();
            file_name == stem && file.1.is_dir()
                || without_type(&file_name) == stem && file.1.is_file()
        };
        // `kinst.zip` is the game, and `kinst` beside it only holds its disk.
        let rank = |file: &&(String, PathBuf)| (file.1.is_dir(), order(&file.0));
        let Some((file, path)) = files.iter().filter(fits).min_by_key(rank) else {
            lost += media.len();
            continue;
        };
        library.entries.push(SourceEntry {
            key: format!("{}/{inside}{file}", system.folder),
            folder: system.folder.clone(),
            path: path.clone(),
            media,
            ..SourceEntry::default()
        });
    }
    if lost > 0 {
        let text = format!("{lost} pictures, videos or manuals fit no game in {}.", system.folder);
        library.notes.push(note("artwork-without-game", &system.path, text));
    }
}

/// `Voyage.cue` starts the game, `Voyage.bin` beside it doesn't.
fn order(file: &str) -> usize {
    let extension = extension(file);
    let starts = ["m3u", "cue", "gdi", "ccd", "mds"];
    starts.iter().position(|start| *start == extension).unwrap_or(starts.len())
}
