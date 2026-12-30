//! Which picture, video or manual goes into which slot of the target.

use super::layout::split_type;
use crate::catalog::files::Status;
use crate::catalog::releases::{Media, Release};
use formats::model::{ExportGame, MediaType};
use formats::paths::file_name;
use formats::rules::{MediaSlot, Target};
use formats::write::media_place;

/// A file of the vault for one slot.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Choice {
    pub slot: usize,
    pub kind: MediaType,
    /// Path in the vault.
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

/// The best file for every slot: the first kind the slot takes, and its main file first.
pub(super) fn choose(target: &Target, release: &Release, without: &[MediaType]) -> Vec<Choice> {
    let mut choices = Vec::new();
    for (index, slot) in target.media.iter().enumerate() {
        let usable = |media: &&Media| {
            media.file.status != Status::Missing
                && !without.contains(&media.kind)
                && fits(slot, media)
        };
        let best = slot
            .from
            .iter()
            .find_map(|kind| release.media.iter().filter(|m| m.kind == *kind).find(usable));
        choices.extend(best.map(|media| Choice {
            slot: index,
            kind: media.kind,
            path: media.file.path.clone(),
            sha256: media.file.sha256.clone().unwrap_or_default(),
            size: media.file.size,
        }));
    }
    choices
}

pub(super) fn is_picture(kind: MediaType) -> bool {
    !matches!(kind, MediaType::Video | MediaType::Manual)
}

/// Pictures can be converted, videos and documents can't.
fn fits(slot: &MediaSlot, media: &Media) -> bool {
    is_picture(media.kind) || slot.formats.contains(&file_type(&media.file.path))
}

fn file_type(path: &str) -> String {
    let kind = split_type(file_name(path)).1.trim_start_matches('.').to_lowercase();
    if kind == "jpeg" { "jpg".into() } else { kind }
}

/// The type the written file will probably have. A picture's name can lie about its content,
/// so the writer has the last word.
fn expected_type(slot: &MediaSlot, choice: &Choice) -> String {
    let kind = file_type(&choice.path);
    if slot.formats.contains(&kind) {
        return kind;
    }
    let mut writable = slot.formats.iter().filter(|kind| matches!(kind.as_str(), "png" | "jpg"));
    writable.next().or(slot.formats.first()).cloned().unwrap_or(kind)
}

/// Bytes the written file will probably have.
pub(super) fn expected_size(slot: &MediaSlot, choice: &Choice) -> u64 {
    let limit = [slot.max, slot.canvas].into_iter().flatten().map(|[w, h]| u64::from(w * h) * 2);
    let same_type = slot.formats.contains(&file_type(&choice.path));
    match limit.min() {
        _ if !is_picture(choice.kind) => choice.size,
        Some(limit) if same_type => limit.min(choice.size),
        Some(limit) => limit,
        None if same_type => choice.size,
        // JPEG to PNG.
        None => choice.size * 4,
    }
}

/// The path of a choice, the same with every other type the launcher would take, and what the
/// device can make out of it.
pub(super) fn paths(
    target: &Target,
    choice: &Choice,
    game: &ExportGame,
    shared: bool,
) -> (String, Vec<String>, Vec<String>) {
    let slot = &target.media[choice.slot];
    let path = |kind: &str| media_place(target, slot, game, kind, shared);
    let expected = path(&expected_type(slot, choice));
    let has_types = slot.path.contains("{ext}") && is_picture(choice.kind);
    let others = slot.formats.iter().filter(|_| has_types).map(|kind| path(kind));
    let others = others.filter(|other| *other != expected).collect();
    let copy = |path: &String| {
        let slot = MediaSlot { path: path.clone(), ..slot.clone() };
        media_place(target, &slot, game, "", shared)
    };
    (expected, others, slot.turned_into.iter().map(copy).collect())
}
