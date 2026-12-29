//! Which product wrote the lists in a copied games folder, by the tags only it writes.

use super::super::{folders_in, read_file};
use std::path::{Path, PathBuf};

const MARKS: [(&str, &[&str]); 5] = [
    ("retrobat", &["<path>.\\"]),
    (
        "es-de",
        &[
            "<alternativeEmulator>",
            "<altemulator>",
            "<completed>",
            "<playtime>",
            "<nogamecount>",
            "<hidemetadata>",
        ],
    ),
    (
        "batocera",
        &["<scrap ", "<gametime>", "<cheevosHash>", "<multidisk>", "<crc32>", "<game id="],
    ),
    ("recalbox", &["source=\"Recalbox\"", "<timeplayed>", "<genreid>", "<lastPatch>"]),
    ("arkos", &["<governor>"]),
];

/// The one with the most of its marks. Without any it is RetroPie, whose reader understands
/// all common tags.
pub(super) fn product(root: &Path) -> &'static str {
    let folders = folders_in(root).into_iter().map(|(_, path)| path);
    let lists = std::iter::once(root.to_path_buf()).chain(folders).filter_map(list_in);
    let texts: Vec<String> = lists
        .filter_map(|list| read_file(&list).ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .collect();
    let count = |marks: &[&str]| {
        marks.iter().filter(|mark| texts.iter().any(|text| text.contains(**mark))).count()
    };
    let mut best = ("retropie", 0);
    for (product, marks) in MARKS {
        let found = count(marks);
        if found > best.1 {
            best = (product, found);
        }
    }
    best.0
}

fn list_in(folder: PathBuf) -> Option<PathBuf> {
    Some(folder.join("gamelist.xml")).filter(|list| list.is_file())
}
