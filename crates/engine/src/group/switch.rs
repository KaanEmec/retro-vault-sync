//! Switch games with their updates and add-ons, joined by title id. Only names are read:
//! the content is encrypted, and keys are never used.

use super::{Game, Grouping, ReleaseKind, Role};
use crate::identify::content::{array, read_at};
use formats::names;
use formats::paths::{extension, file_name};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::Path;

/// The digits that the id of a game shares with those of its updates and add-ons.
/// Eden and Ryujinx group files the same way.
const GAME: u64 = !0x1FFF;

struct Title {
    path: String,
    role: Role,
    version: u32,
}

impl Grouping<'_> {
    pub(super) fn switch_titles(&mut self) {
        let mut sets: BTreeMap<u64, Vec<Title>> = BTreeMap::new();
        let packages: Vec<String> = self
            .free()
            .filter(|file| matches!(extension(&file.path).as_str(), "nsp" | "nsz" | "xci" | "xcz"))
            .map(|file| file.path.clone())
            .collect();
        for path in packages {
            match read_title(&self.scan.full_path(&path), &path) {
                Ok((base, title)) => sets.entry(base).or_default().push(title),
                Err((code, text)) => {
                    let mut game = Game::single(ReleaseKind::Game, &path);
                    game.system = Some("switch".into());
                    game.notes.push(self.note(code, &path, text));
                    self.push(game);
                }
            }
        }
        sets.into_values().for_each(|titles| self.switch_game(titles));
    }

    fn switch_game(&mut self, mut titles: Vec<Title>) {
        // The game, then updates from the newest to the oldest, then add-ons.
        let order = |title: &Title| match title.role {
            Role::Entry => 0,
            Role::Update => 1,
            _ => 2,
        };
        titles.sort_by(|a, b| (order(a), b.version, &a.path).cmp(&(order(b), a.version, &b.path)));
        let bases = titles.iter().filter(|title| title.role == Role::Entry).count();
        let mut game = Game::new(ReleaseKind::Game, &titles[0].path);
        game.system = Some("switch".into());
        // Two files of one game, such as a card image and a package, stay two entries.
        for copy in titles.drain(1.min(bases)..bases) {
            let mut other = Game::single(ReleaseKind::Game, &copy.path);
            other.system = Some("switch".into());
            let text = "Another file holds the same game. Updates are kept with the other one.";
            other.notes.push(self.note("same-title-twice", &copy.path, text));
            self.push(other);
        }
        if bases == 0 {
            game.kind = ReleaseKind::Orphan;
            let text = "The game of this update or add-on wasn't found.";
            game.notes.push(self.note("update-without-game", &titles[0].path, text));
        }
        titles.iter().for_each(|title| game.add(&title.path, title.role, None));
        self.push(game);
    }
}

type Problem = (&'static str, &'static str);

/// The id of the game, and what this file adds to it.
fn read_title(full_path: &Path, path: &str) -> Result<(u64, Title), Problem> {
    let named = names::parse(file_name(path), false).title_id;
    let named = named.and_then(|id| u64::from_str_radix(&id, 16).ok());
    let tickets = tickets(full_path);
    let games: BTreeSet<u64> = tickets.iter().map(|id| id & GAME).collect();
    let id = match named {
        _ if games.len() > 1 => {
            return Err((
                "several-titles",
                "This package holds several games, so it is kept as it is.",
            ));
        }
        Some(id) if !tickets.is_empty() && !games.contains(&(id & GAME)) => {
            return Err((
                "title-id-differs",
                "The id in the name and the one in the package differ.",
            ));
        }
        Some(id) => id,
        None if tickets.len() == 1 => tickets.into_iter().next().unwrap_or_default(),
        None => {
            return Err((
                "title-id-unknown",
                "Neither the name nor the package tells which title this is.",
            ));
        }
    };
    let role = match id & !GAME {
        0 => Role::Entry,
        0x800 => Role::Update,
        _ => Role::Addon,
    };
    Ok((id & GAME, Title { path: path.to_string(), role, version: version(file_name(path)) }))
}

/// `[v65536]`. The version players see, such as `[1.0.1]`, can't be compared.
fn version(name: &str) -> u32 {
    let tags = name.split('[').filter_map(|tag| tag.split_once(']'));
    let mut versions = tags.filter_map(|(tag, _)| tag.strip_prefix(['v', 'V'])?.parse().ok());
    versions.next().unwrap_or(0)
}

/// Title ids from the ticket names in a package, whose list of files isn't encrypted.
fn tickets(path: &Path) -> BTreeSet<u64> {
    let Ok(mut file) = File::open(path) else { return BTreeSet::new() };
    let number =
        |data: &[u8], at| array(data, at).map_or(0, |bytes| u32::from_le_bytes(bytes) as usize);
    let head = read_at(&mut file, 0, 16);
    if !head.starts_with(b"PFS0") {
        return BTreeSet::new();
    }
    let (count, names_len) = (number(&head, 4).min(4096), number(&head, 8).min(1 << 20));
    let list = read_at(&mut file, 16, count * 24 + names_len);
    let names = list.get(count * 24..).unwrap_or_default();
    let id = |entry: usize| {
        let name = names.get(number(&list, entry * 24 + 16)..)?;
        let name = std::str::from_utf8(name.split(|&byte| byte == 0).next()?).ok()?;
        let id = name.strip_suffix(".tik")?.get(..16)?;
        u64::from_str_radix(id, 16).ok()
    };
    (0..count).filter_map(id).collect()
}
