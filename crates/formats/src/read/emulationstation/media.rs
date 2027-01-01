//! Artwork: first what the tags name, then what the product would find by file name.

use super::files::{Files, sorted};
use crate::model::{MediaType, SourceMedia};
use MediaType::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Gamelist tag, the kind it holds, and whether the tag leaves that open. The scraper's default
/// is a screenshot in `image`, but people change it.
const TAGS: [(&str, MediaType, bool); 18] = [
    ("image", Screenshot, true),
    ("thumbnail", Cover, true),
    ("marquee", Logo, true),
    ("video", Video, false),
    ("wheel", Logo, false),
    ("fanart", Fanart, false),
    ("titleshot", TitleScreen, false),
    ("boxart", Cover, false),
    ("boxback", BackCover, false),
    ("cartridge", PhysicalMedia, false),
    ("mix", Mix, false),
    ("bezel", Bezel, false),
    ("magazine", Other, false),
    ("manual", Manual, false),
    ("map", Map, false),
    // Recalbox 10.1. `tips` is a text file of hints.
    ("box", Cover, false),
    ("logo", Logo, false),
    ("tips", Other, false),
];

const PICTURES: &[&str] = &["png", "jpg", "jpeg"];
const VIDEOS: &[&str] = &["mp4", "mkv", "avi"];

/// Folder, ending after the game's name, kind and file types. Scrapers of the family write these
/// names, and the programs look for some of them when a tag is empty. RetroPie keeps videos in
/// `images`.
const NAMED: [(&str, &str, MediaType, bool, &[&str]); 16] = [
    ("images", "-image", Screenshot, true, PICTURES),
    ("images", "", Screenshot, true, PICTURES),
    ("images", "-thumb", Cover, true, PICTURES),
    ("images", "-marquee", Logo, true, PICTURES),
    ("images", "-wheel", Logo, false, PICTURES),
    ("images", "-fanart", Fanart, false, PICTURES),
    ("images", "-titleshot", TitleScreen, false, PICTURES),
    ("images", "-box", Cover, false, PICTURES),
    ("images", "-boxback", BackCover, false, PICTURES),
    ("images", "-cartridge", PhysicalMedia, false, PICTURES),
    ("images", "-map", Map, false, PICTURES),
    ("images", "-bezel", Bezel, false, PICTURES),
    ("images", "-launching", Other, false, PICTURES),
    ("images", "-video", Video, false, VIDEOS),
    ("videos", "-video", Video, false, VIDEOS),
    ("manuals", "-manual", Manual, false, &["pdf"]),
];

pub(super) fn kind_of_tag(tag: &str) -> (MediaType, bool) {
    let found = TAGS.iter().find(|(name, ..)| *name == tag);
    found.map_or((Other, true), |&(_, kind, guessed)| (kind, guessed))
}

/// The pictures of one system folder, by the lower case name without type.
pub(super) struct ByName(HashMap<(&'static str, String), Vec<(String, PathBuf)>>);

impl ByName {
    pub fn index(system: &Path, files: &mut Files) -> ByName {
        let mut found: HashMap<_, Vec<_>> = HashMap::new();
        for folder in ["images", "videos", "manuals"] {
            let Some(path) = files.find(system, folder) else { continue };
            for name in sorted(&path) {
                let Some((stem, extension)) = name.rsplit_once('.') else { continue };
                let key = (folder, stem.to_lowercase());
                let file = (extension.to_ascii_lowercase(), path.join(&name));
                found.entry(key).or_default().push(file);
            }
        }
        ByName(found)
    }

    /// Adds the files of kinds no tag gave. `names` are the file name without type and the title,
    /// as KNULLI and ArkOS look for the shown name.
    pub fn add(&self, names: &[&str], media: &mut Vec<SourceMedia>) {
        for (folder, ending, kind, guessed, types) in NAMED {
            if media.iter().any(|m| m.kind == kind) {
                continue;
            }
            let found = names.iter().find_map(|name| {
                let files = self.0.get(&(folder, format!("{name}{ending}").to_lowercase()))?;
                files.iter().find(|(extension, _)| types.contains(&extension.as_str()))
            });
            if let Some((_, path)) = found
                && !media.iter().any(|m| m.path == *path)
            {
                media.push(SourceMedia {
                    kind,
                    path: path.clone(),
                    guessed,
                    smaller: false,
                    provided: None,
                    region: None,
                });
            }
        }
    }
}

/// RetroPie shows only `image`, so an export puts the cover there too when the game has no
/// other picture for it. Such a copy is the cover, not a screenshot.
///
/// It runs on every list that the reader takes for RetroPie's, which includes a copy of the
/// lists of another EmulationStation without the marks of its product. Only a screenshot that
/// is byte for byte one of the game's covers changes.
pub(super) fn find_copies_of_the_cover(media: &mut [SourceMedia]) {
    let has = |kind: MediaType| media.iter().any(|m| m.kind == kind);
    if !has(Cover) || !has(Screenshot) {
        return;
    }
    let size = |path: &Path| std::fs::metadata(path).ok().map(|found| found.len());
    let covers: Vec<(u64, PathBuf)> = media
        .iter()
        .filter(|m| m.kind == Cover)
        .filter_map(|m| Some((size(&m.path)?, m.path.clone())))
        .collect();
    for copy in media.iter_mut().filter(|m| m.kind == Screenshot) {
        let Some(copy_size) = size(&copy.path) else { continue };
        let same_size = covers.iter().filter(|(cover_size, _)| *cover_size == copy_size);
        let mut same_size = same_size.peekable();
        if same_size.peek().is_none() {
            continue;
        }
        let Ok(bytes) = std::fs::read(&copy.path) else { continue };
        if same_size.any(|(_, cover)| std::fs::read(cover).is_ok_and(|cover| cover == bytes)) {
            copy.kind = Cover;
        }
    }
}
