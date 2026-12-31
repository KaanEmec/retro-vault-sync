//! What every target promises, checked with its real rule file. A new rule file is included
//! by being there. `cargo test -p formats all_targets -- --nocapture` prints a line for each.

use formats::gamelist::{self, Dialect};
use formats::hyperspin;
use formats::model::{ExportGame, Field, Rendered};
use formats::rules::{self, DiscLayout, Target, Writer};
use formats::write::{Destination, media_place, place, render};
use formats::{attract, minui, muos, paths, pegasus, playlist, steam_srm, systems};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path};

type Files = BTreeMap<String, Vec<u8>>;

/// The playlist of a game with discs, and what the launcher lists for it.
fn discs(target: &Target) -> (&'static str, &'static str) {
    match target.roms.discs {
        DiscLayout::FolderAsFile => ("Voyage.m3u/Voyage.m3u", "Voyage.m3u"),
        DiscLayout::OwnFolder | DiscLayout::OneFolder => ("Voyage/Voyage.m3u", "Voyage"),
        DiscLayout::Beside | DiscLayout::Hidden => ("Voyage.m3u", "Voyage.m3u"),
    }
}

/// Every kind of file name, title, detail and picture, in up to three consoles.
fn library(target: &Target) -> Vec<ExportGame> {
    let long = "潮".repeat(120);
    let mut names = vec![
        (discs(target).0, "Voyage: Collector's Cut"),
        ("Orbit (World) (Rev 1).zip", "Orbit"),
        ("Drift & Run!.zip", "Drift & Run \"2\" <Night> / Day?"),
        ("Océan 海.zip", "Océan 海"),
        ("Dr. Moss.zip", "Dr. Moss = 100%\tand\nmore"),
        ("Lantern.7z", ""),
        ("Lantern.zip", "Lantern Two"),
        ("Tide [b].zip", &long),
    ];
    if target.roms.subfolders {
        names.push(("Hacks/Orbit (World) (Rev 1).zip", "Orbit: Hacked"));
    }
    let set = systems::folders(&target.folders).unwrap();
    let mut games = Vec::new();
    for row in ["psx", "snes", "arcade"].iter().filter_map(|system| set.for_system(system)) {
        for (entry, title) in &names {
            let mut game = ExportGame {
                system: row.system.into(),
                folder: row.name.into(),
                entry: entry.to_string(),
                fields: Field::ALL.iter().map(|field| (*field, value(*field).into())).collect(),
                ..ExportGame::default()
            };
            game.fields.insert(Field::Title, title.to_string());
            for slot in &target.media {
                let shared = entry.starts_with("Lantern");
                let path = media_place(target, slot, &game, &slot.formats[0], shared);
                game.media.push((slot.from[0], path));
            }
            games.push(game);
        }
    }
    games
}

fn value(field: Field) -> &'static str {
    match field {
        Field::Players => "1-4",
        Field::Rating => "0.86",
        Field::ReleaseDate => "1998-10",
        Field::LastPlayed => "1998-10-03T12:30:00",
        Field::PlayCount | Field::PlayTime => "7",
        Field::Favorite | Field::Completed | Field::KidGame | Field::Broken => "true",
        Field::Hidden => "false",
        Field::Emulator => "libretro",
        Field::Core => "swanstation",
        _ => "Moss & \"Co\"\nLtd",
    }
}

/// What the device has before the export.
fn device(target: &Target, games: &[ExportGame]) -> Files {
    let mut files = Files::new();
    let mut add = |path: &str, text: &str| files.insert(path.into(), text.into());
    let sections =
        "[A]\nromDirs = /mnt/SDCARD/Roms/PS/\naliasFile = /mnt/SDCARD/.simplemenu/a.txt\n";
    if let Some(folder) = target.options.get("section-groups") {
        add(&folder.replace('*', "a"), sections);
        add(".simplemenu/a.txt", "mine=Mine\n");
    }
    if let Some(path) = target.options.get("title-file") {
        add(path, "mine,Mine\n");
    }
    if let Some(path) = target.field(Field::Emulator).and_then(|rule| rule.file.as_ref()) {
        for game in games {
            add(&place(target, path, game), "mine=1\n");
        }
    }
    for game in games {
        for list in target.lists.iter().map(|list| place(target, list, game)).take(1) {
            match list.rsplit_once('.') {
                Some((_, "xml"))
                    if matches!(target.writer, Writer::Hyperspin | Writer::Retrofe) =>
                {
                    let game = "<game name=\"mine\"><description>Mine</description></game>";
                    add(&list, &format!("<menu>\n  {game}\n</menu>"))
                }
                _ if target.writer == Writer::Launchbox => add(
                    &list,
                    r"<LaunchBox><Game><ApplicationPath>mine.zip</ApplicationPath><ID>1</ID><Title>Mine</Title><Shelf>mine</Shelf></Game></LaunchBox>",
                ),
                Some((_, "xml")) => add(
                    &list,
                    "<gameList><game><path>./mine.zip</path><name>Mine</name><shelf>mine</shelf></game></gameList>",
                ),
                Some((_, "lpl")) => {
                    add(&list, r#"{"items": [{"path": "/mine.zip", "label": "Mine"}]}"#)
                }
                Some((_, "csv")) => add(&list, "/mine.zip\tMine\t0\n"),
                Some((_, "json")) => add(&list, r#"[{"title": "Mine", "target": "/mine"}]"#),
                _ if target.writer == Writer::Pegasus => {
                    add(&list, "collection: Mine\nlaunch: mine\n\ngame: Mine\nfile: mine.zip\n")
                }
                _ => add(&list, "mine.zip\tMine\n"),
            };
        }
    }
    files
}

fn export(target: &Target, root: &str, games: &[ExportGame], files: &Files) -> Rendered {
    let read = |path: &str| files.get(path).cloned();
    let names = |folder: &str| {
        let below =
            |path: &String| path.strip_prefix(folder)?.strip_prefix('/').map(str::to_string);
        files.keys().filter_map(below).filter(|name| !name.contains('/')).collect()
    };
    let destination = Destination {
        root: Path::new(""),
        read: &read,
        files: &names,
        same: &|_, _| false,
        is_ours: &|_| false,
    };
    // Targets that start games themselves need a command. The others ignore it.
    let command = "/usr/bin/retroarch -L {core} {file}";
    render(target, Some(root), Some(command), games, &Default::default(), &destination).unwrap()
}

/// How often each game is in the list of its console, by what the launcher lists.
fn listed(target: &Target, root: &str, files: &Files, game: &ExportGame) -> Vec<String> {
    let Some(list) = target.lists.first().map(|list| place(target, list, game)) else {
        return Vec::new();
    };
    let bytes = &files[&list];
    let roms = place(target, &target.roms.path, game);
    match target.writer {
        Writer::Gamelist | Writer::ImgsFolder => {
            let list = gamelist::read(bytes, Dialect::of(&target.product)).unwrap();
            list.entries.into_iter().map(|entry| entry.file).collect()
        }
        Writer::Hyperspin | Writer::Retrofe => {
            let entries = hyperspin::read(bytes).unwrap().entries;
            entries.into_iter().map(|entry| entry.name).collect()
        }
        Writer::Playlist => {
            let start = format!("{root}/{roms}/");
            let paths: Vec<String> = match list.ends_with(".csv") {
                true => {
                    let text = String::from_utf8_lossy(bytes).replace('\\', "/");
                    text.lines()
                        .filter_map(|line| line.split('\t').next())
                        .map(Into::into)
                        .collect()
                }
                false => {
                    let list = playlist::read(bytes).unwrap();
                    let items = list["items"].as_array().unwrap().iter();
                    items.map(|item| item["path"].as_str().unwrap().replace('\\', "/")).collect()
                }
            };
            let start = start.replace('\\', "/");
            paths.iter().filter_map(|path| path.strip_prefix(&start)).map(Into::into).collect()
        }
        Writer::Minui => minui::parse_map(minui::Launcher::Minui, bytes)
            .into_iter()
            .map(|line| line.file)
            .collect(),
        Writer::SteamRomManager => {
            let start = format!("{root}/{roms}/");
            let items = steam_srm::read(bytes).unwrap();
            let files = items.iter().filter_map(|item| item.get("romFile")?.as_str());
            files.filter_map(|file| file.strip_prefix(&start)).map(Into::into).collect()
        }
        Writer::Launchbox => {
            let text = String::from_utf8_lossy(bytes).replace("&amp;", "&");
            let start = format!("<ApplicationPath>{roms}/").replace('/', "\\");
            let files = text.split(&start).skip(1).filter_map(|rest| rest.split('<').next());
            files.map(|file| file.replace('\\', "/")).collect()
        }
        Writer::AttractMode => {
            let text = String::from_utf8_lossy(bytes);
            text.lines().filter_map(|line| attract::values(line).into_iter().next()).collect()
        }
        Writer::Pegasus => {
            let metadata = pegasus::parse(std::str::from_utf8(bytes).unwrap());
            let files = metadata.games().flat_map(|game| game.files().collect::<Vec<_>>());
            files.map(Into::into).collect()
        }
        Writer::Muos | Writer::Folders => Vec::new(),
    }
}

/// The first promise that a target breaks.
fn broken_promise(target: &Target) -> Option<String> {
    let runs_on = |host: &str| target.runs_on.iter().any(|name| name == host);
    let root = match () {
        _ if runs_on("windows") && target.writer == Writer::Playlist => r"D:\Games",
        _ if target.options.contains_key("device-root") => &target.options["device-root"],
        _ => "/storage/1A2B-3C4D",
    };
    let games = library(target);
    if games.is_empty() {
        return Some("it has none of the three consoles".into());
    }
    let before = device(target, &games);
    let first = export(target, root, &games, &before);
    if !first.unreadable.is_empty() {
        return Some(format!("it can't read {:?}", first.unreadable));
    }

    let mut after = before.clone();
    after.extend(first.files.iter().cloned());
    let mut reversed = games.clone();
    reversed.reverse();
    for games in [&games, &reversed] {
        if export(target, root, games, &after).files != first.files {
            return Some("a second export changes something".into());
        }
    }

    let media = games.iter().flat_map(|game| &game.media).map(|(_, path)| path);
    for path in first.files.iter().map(|(path, _)| path).chain(media) {
        let inside = Path::new(path).components().all(|part| matches!(part, Component::Normal(_)));
        if !inside || path.contains(['{', '}', '\\']) {
            return Some(format!("{path} is not a path below the export root"));
        }
    }
    for (path, bytes) in &before {
        let kept = String::from_utf8_lossy(&after[path]).to_lowercase().contains("mine");
        if String::from_utf8_lossy(bytes).contains("mine") && !kept {
            return Some(format!("{path} lost what only the device had"));
        }
    }

    for game in &games {
        let entry = if game.entry == discs(target).0 && target.writer != Writer::Playlist {
            discs(target).1
        } else {
            &game.entry
        };
        let found = listed(target, root, &after, game);
        // A map lies beside its games and has only titles the device wouldn't show.
        let (name, titled) = match target.writer {
            Writer::Minui => {
                let name = entry.rsplit('/').next().unwrap_or(entry);
                let title = &game.fields[&Field::Title];
                let titled = match target.id.as_str() {
                    // It names a game with discs after its folder, and any other title than the
                    // whole file name gets a line.
                    "cannoli" => name.rsplit_once('.').is_some_and(|(stem, _)| title != stem),
                    _ => *title != minui::display_name(name),
                };
                (name, !title.is_empty() && titled)
            }
            Writer::Hyperspin | Writer::Retrofe => (entry.rsplit_once('.').unwrap().0, true),
            // The type of the file isn't in the list.
            Writer::AttractMode => (paths::file_stem(entry), true),
            _ => (entry, !target.lists.is_empty()),
        };
        let count = found.iter().filter(|other| *other == name).count();
        if count != usize::from(titled) {
            return Some(format!("{} is {count} times in the list", game.entry));
        }
    }
    missing_name(target, &games, &after)
        .or_else(|| missing_picture(target, &games, &after))
        .or_else(|| unnamed_clash(&games, &first))
}

/// muOS has its titles in a file of names.
fn missing_name(target: &Target, games: &[ExportGame], files: &Files) -> Option<String> {
    let path = target.options.get("names")?;
    let entry = discs(target).0;
    let game = games.iter().find(|game| game.entry == entry)?;
    let names = files.get(&place(target, path, game)).map(|file| muos::parse_names(file).unwrap());
    let found = names.is_some_and(|names| names.get("voyage") == game.fields.get(&Field::Title));
    (!found).then(|| "a title is missing in the names file".into())
}

/// Where a launcher finds pictures by a tag, each written picture needs one.
fn missing_picture(target: &Target, games: &[ExportGame], files: &Files) -> Option<String> {
    let has_tag = |name: &str| ["image", "thumbnail"].contains(&name);
    if !target.media.iter().any(|slot| has_tag(&slot.name)) {
        return None;
    }
    // Recalbox itself writes paths without `./`.
    let start = if target.product == "recalbox" { "" } else { "./" };
    let text = |path: &str| String::from_utf8_lossy(&files[path]).into_owned();
    let mut lists: HashMap<String, String> = HashMap::new();
    for game in games {
        let list = place(target, &target.lists[0], game);
        let list = lists.entry(list.clone()).or_insert_with(|| text(&list));
        let roms = place(target, &target.roms.path, game);
        for (_, path) in &game.media {
            let below = path.strip_prefix(&format!("{roms}/")).unwrap_or(path);
            if !list.contains(&format!(">{start}{}<", below.replace('&', "&amp;"))) {
                return Some(format!("no tag for {path}"));
            }
        }
    }
    None
}

/// Two games may share a picture only if the report says so.
fn unnamed_clash(games: &[ExportGame], rendered: &Rendered) -> Option<String> {
    let mut seen = BTreeSet::new();
    let media = games.iter().flat_map(|game| &game.media);
    let shared = media.into_iter().find(|(_, path)| !seen.insert(path))?;
    let named = rendered.notes.iter().any(|note| note.code == "shared-picture");
    (!named).then(|| format!("nobody says that games share {}", shared.1))
}

#[test]
fn all_targets_keep_their_promises() {
    let mut broken = Vec::new();
    for target in rules::all() {
        let problem = broken_promise(target);
        println!("{:18} {}", target.id, problem.as_deref().unwrap_or("ok"));
        broken.extend(problem.map(|problem| format!("{}: {problem}", target.id)));
    }
    assert!(broken.is_empty(), "\n{}", broken.join("\n"));
}

#[test]
fn all_targets_would_fail_with_a_wrong_artwork_folder() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/rules/batocera.toml");
    let text = std::fs::read_to_string(path).unwrap();
    let wrong = text.replace("\"roms/{folder}/images/", "\"art/{folder}/");
    let problem = broken_promise(&Target::parse("batocera", &wrong).unwrap());
    assert!(problem.is_some_and(|problem| problem.starts_with("no tag for art/")));
}
