//! Small vaults with invented games, for the tests of this crate.

use crate::catalog::edits::Imported;
use crate::catalog::files::{FileKind, NewFile};
use crate::catalog::releases::{NewMedia, NewPart, NewRelease, ReleaseKind, Role};
use crate::catalog::{Catalog, MIGRATIONS};
use crate::hash::sha256_of;
use crate::vault::Vault;
use formats::model::{Field, Fields, MediaType, SourceEntry};
use rusqlite::Connection;
use std::fs;
use std::time::UNIX_EPOCH;
use tempfile::TempDir;

/// An empty vault in the folder `vault` of a temporary folder. Its bin is the folder `bin` beside it.
pub fn vault() -> (TempDir, Vault) {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = Vault::create(&dir.path().join("vault")).unwrap();
    vault.bin = fixtures::bin;
    (dir, vault)
}

/// Takes a catalog back to the version before the step that has `first`, without the tables of
/// that step and later ones.
pub fn back_to_before(catalog: &Connection, first: &str) {
    let at = MIGRATIONS.iter().position(|step| step.contains(first)).unwrap();
    for step in &MIGRATIONS[at..] {
        for (what, of) in [("TRIGGER", "CREATE TRIGGER "), ("TABLE", "CREATE TABLE ")] {
            for made in step.split(of).skip(1) {
                let name = made.split_whitespace().next().unwrap();
                catalog.execute_batch(&format!("DROP {what} {name};")).unwrap();
            }
        }
    }
    catalog.pragma_update(None, "user_version", at as i64).unwrap();
}

/// Writes a file into the vault and adds it to the catalog, as an import does.
pub fn put(vault: &Vault, kind: FileKind, path: &str, bytes: &[u8]) -> i64 {
    let place = vault.resolve(path).unwrap();
    fs::create_dir_all(place.parent().unwrap()).unwrap();
    fs::write(&place, bytes).unwrap();
    let time = fs::metadata(&place).unwrap().modified().unwrap();
    let file = NewFile {
        path: path.into(),
        kind,
        size: bytes.len() as u64,
        mtime: time.duration_since(UNIX_EPOCH).unwrap().as_secs() as i64,
        sha256: Some(sha256_of(bytes)),
    };
    vault.catalog.add_file(&file).unwrap()
}

/// A file that is only in the catalog.
pub fn listed_file(catalog: &Catalog, kind: FileKind, path: &str, size: u64) -> i64 {
    let file = NewFile { path: path.into(), kind, size, mtime: 0, sha256: None };
    catalog.add_file(&file).unwrap()
}

pub fn details(source: Option<i64>, values: &[(Field, &str)]) -> Imported {
    let values = values.iter().map(|(field, text)| (*field, text.to_string())).collect();
    Imported { source, values, raw: Fields::new() }
}

/// A game with a title and nothing else.
pub fn game(system: &str, title: &str) -> NewRelease {
    NewRelease {
        system: system.into(),
        kind: ReleaseKind::Game,
        game: None,
        details: details(None, &[(Field::Title, title)]),
        parts: Vec::new(),
        media: Vec::new(),
    }
}

pub fn part(name: &str, file: i64, role: Role) -> NewPart {
    let is_entry = matches!(role, Role::Entry | Role::Playlist);
    NewPart { name: name.into(), file: Some(file), role, is_entry, disc: None }
}

pub fn media(file: i64, kind: MediaType) -> NewMedia {
    NewMedia { file, kind, region: None, language: None, disc: None, source: None, smaller: false }
}

/// A two-disc game from an ES-DE library, with two covers and a field nobody knows.
pub fn voyage(vault: &Vault) -> i64 {
    let catalog = &vault.catalog;
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    let rom =
        |name: &str| put(vault, FileKind::Rom, &format!("roms/psx/Voyage/{name}"), name.as_bytes());
    let on_disc = |disc, part| NewPart { disc: Some(disc), ..part };
    let mut parts = vec![part("Voyage.m3u", rom("Voyage.m3u"), Role::Playlist)];
    for (disc, name, role) in [
        (1, "D1/Day.cue", Role::Descriptor),
        (1, "D1/Day data.bin", Role::Track),
        (1, "D1/Day audio.bin", Role::Track),
        (2, "D2/Night.cue", Role::Descriptor),
        (2, "D2/Night.bin", Role::Track),
    ] {
        parts.push(on_disc(disc, part(name, rom(name), role)));
    }
    let covers = ["Voyage.png", "Voyage (2).png"].map(|name| {
        let path = format!("media/psx/covers/{name}");
        media(put(vault, FileKind::Media, &path, name.as_bytes()), MediaType::Cover)
    });
    let values = [
        (Field::Title, "Voyage & Tide"),
        (Field::SortTitle, "Voyage"),
        (Field::Rating, "0.8"),
        (Field::ReleaseDate, "1998-10-03"),
        (Field::Favorite, "true"),
    ];
    let details = details(Some(source), &values);
    let record = SourceEntry {
        key: "psx/Sea/Voyage.m3u".into(),
        folder: "psx".into(),
        path: "/cards/old/ROMs/psx/Sea/Voyage.m3u".into(),
        fields: details.values.clone(),
        extra: vec![("x-fixture".into(), "keep this field".into())],
        ..SourceEntry::default()
    };
    let release = NewRelease { details, parts, media: covers.to_vec(), ..game("psx", "") };
    let id = catalog.add_release(&release).unwrap();
    catalog.keep_record(source, Some(id), &record).unwrap();
    id
}
