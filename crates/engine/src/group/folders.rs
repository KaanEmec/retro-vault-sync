//! Folders that are one game: installed trees, and folders named like a file.

use super::{Game, Grouping, ReleaseKind, Role, is_below};
use crate::identify::types;
use crate::scan::FoundFile;
use formats::paths::{extension, file_name, join, parent};
use std::collections::BTreeMap;

/// What makes a folder a game.
struct Shape {
    system: Option<&'static str>,
    /// The file that starts it.
    start: Option<String>,
}

/// `Paper Harbor-UPDATE` beside `Paper Harbor`, read by shadPS4.
const PS4_EXTRAS: [(&str, Role); 3] =
    [("-UPDATE", Role::Update), ("-patch", Role::Update), ("-mods", Role::Addon)];

impl Grouping<'_> {
    pub(super) fn game_folders(&mut self) {
        let scan = self.scan;
        let mut shapes: BTreeMap<&str, Shape> = BTreeMap::new();
        for file in scan.files.iter().filter(|file| file.link_to.is_none()) {
            if let Some((folder, shape)) = self.shape(&file.path) {
                let known = shapes.entry(folder).or_insert(Shape { system: None, start: None });
                known.system = known.system.or(shape.system);
                known.start = known.start.take().or(shape.start);
            }
        }
        // The outermost folder is the game. Parents sort before their children.
        let mut games: Vec<(&str, Shape)> = Vec::new();
        for (folder, shape) in shapes {
            if !games.iter().rev().any(|(outer, _)| is_below(folder, outer)) {
                games.push((folder, shape));
            }
        }
        for (folder, shape) in games {
            let files = scan.below(folder);
            if PS4_EXTRAS.iter().any(|(suffix, _)| folder.ends_with(suffix))
                && self.is_title(folder)
            {
                continue;
            }
            let mut game = whole(folder, files, shape.system, shape.start);
            if let Some(start) =
                game.start.clone().filter(|start| super::discs::is_descriptor(start))
            {
                self.order_by_descriptor(&mut game, &start);
            }
            self.push(game);
        }
        self.ps4_extras();
    }

    /// Looks at one file for a sign that a folder above it is a game.
    fn shape<'p>(&self, path: &'p str) -> Option<(&'p str, Shape)> {
        let shape =
            |system, start: Option<&str>| Shape { system, start: start.map(str::to_string) };
        let folder = parent(path);
        let (name, folder_name) =
            (file_name(path).to_lowercase(), file_name(folder).to_lowercase());
        let up = parent(folder);

        // `Voyage.m3u/Voyage.m3u`: ES-DE starts the file inside.
        if !folder.is_empty() && name == folder_name && name.contains('.') {
            return Some((folder, shape(system_of_suffix(folder), Some(path))));
        }
        if let Some(named) = ancestors(folder).find(|folder| system_of_suffix(folder).is_some()) {
            return Some((
                named,
                shape(system_of_suffix(named), program(path, &name, &folder_name)),
            ));
        }
        match (folder_name.as_str(), name.as_str()) {
            ("usrdir", "eboot.bin") if file_name(up).eq_ignore_ascii_case("ps3_game") => {
                Some((parent(up), shape(Some("ps3"), Some(path))))
            }
            ("usrdir", "eboot.bin") => Some((up, shape(Some("ps3"), Some(path)))),
            (_, "ps3_disc.sfb") => Some((folder, shape(Some("ps3"), None))),
            ("code", name) if name.ends_with(".rpx") => Some((up, shape(Some("wiiu"), Some(path)))),
            ("sce_sys", "param.sfo") => {
                let program = join(up, "eboot.bin");
                let is_title = self.scan.find(&program).is_some();
                is_title.then(|| (up, shape(None, Some(&program))))
            }
            (_, "default.xex") => Some((folder, shape(Some("xbox360"), Some(path)))),
            (_, "default.xbe") => Some((folder, shape(Some("xbox"), Some(path)))),
            (_, name) if matches!(extension(name).as_str(), "scummvm" | "svm") => {
                let own_folder = !folder.is_empty() && !self.consoles.contains_key(folder);
                own_folder.then(|| (folder, shape(Some("scummvm"), Some(path))))
            }
            // A list that leaves out the other files says itself when a whole folder is the game.
            (_, name) if is_program(name) && self.scan.unlisted.is_none() => {
                self.computer_game(folder).map(|game| (game, shape(None, None)))
            }
            _ => None,
        }
    }

    /// The folder of a DOS or Windows game that has a program in `folder`.
    fn computer_game<'p>(&self, folder: &'p str) -> Option<&'p str> {
        let console =
            ancestors(folder).chain([""]).find(|folder| self.consoles.contains_key(*folder));
        let base = console.unwrap_or("");
        let game = ancestors(folder)
            .take_while(|folder| *folder != base)
            .last()
            .filter(|f| !f.is_empty())?;
        let is_computer = |system: &str| system == "dos" || system.starts_with("windows");
        if console.is_some_and(|folder| is_computer(&self.consoles[folder])) {
            return Some(game);
        }
        // Without a console folder around it, only a folder with nothing but the program's
        // own files is surely one game.
        let alone = |file: &FoundFile| !types::is_cartridge(&extension(&file.path));
        (console.is_none() && self.scan.below(folder).iter().all(alone)).then_some(folder)
    }

    /// Brings playlist, discs and tracks of a folder into their order. The other files follow.
    fn order_by_descriptor(&mut self, game: &mut Game, start: &str) {
        let mut ordered = self.described(start);
        game.parts.iter().for_each(|part| ordered.add(&part.path, Role::Member, None));
        game.parts = ordered.parts;
        game.missing = ordered.missing;
        game.notes = ordered.notes;
    }

    /// An unpacked PS4 or Vita title.
    fn is_title(&self, folder: &str) -> bool {
        self.scan.find(&join(folder, "sce_sys/param.sfo")).is_some()
    }

    fn ps4_extras(&mut self) {
        let extras: Vec<(&str, Role)> = self
            .free()
            .flat_map(|file| ancestors(parent(&file.path)))
            .filter_map(|folder| {
                let (_, role) = PS4_EXTRAS.iter().find(|(suffix, _)| folder.ends_with(suffix))?;
                Some((folder, *role))
            })
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .collect();
        for (folder, role) in extras {
            let base = folder.rsplit_once('-').map_or(folder, |(base, _)| base);
            let files = self.scan.below(folder);
            let base_is_title = self.is_title(base);
            if let Some(game) =
                self.games.iter_mut().find(|game| base_is_title && game.entry == base)
            {
                files.iter().for_each(|file| game.add(&file.path, role, None));
                self.taken.extend(files.iter().map(|file| file.path.clone()));
            } else if self.is_title(folder) {
                let mut game = whole(folder, files, Some("ps4"), None);
                game.kind = ReleaseKind::Orphan;
                game.parts.iter_mut().for_each(|part| part.role = role);
                game.notes.push(self.note(
                    "update-without-game",
                    folder,
                    "The game of this update wasn't found.",
                ));
                self.push(game);
            }
        }
    }
}

/// A game that is a whole folder.
pub(super) fn whole(
    folder: &str,
    files: &[FoundFile],
    system: Option<&'static str>,
    start: Option<String>,
) -> Game {
    let mut game =
        Game { system: system.map(str::to_string), ..Game::new(ReleaseKind::Game, folder) };
    for file in files {
        let role = if start.as_ref() == Some(&file.path) { Role::Entry } else { Role::Member };
        game.add(&file.path, role, None);
    }
    game.start = start;
    game
}

/// The console of a file or folder with a type that launchers made up for one console.
pub(super) fn system_of_suffix(path: &str) -> Option<&'static str> {
    Some(match extension(path).as_str() {
        "ps3" => "ps3",
        "ps4" => "ps4",
        "psvita" => "psvita",
        "pc" | "dos" => "dos",
        "wine" | "windows" => "windows",
        "scummvm" | "svm" => "scummvm",
        "daphne" => "daphne",
        _ => return None,
    })
}

/// The start file of a folder that is known by its name.
fn program<'p>(path: &'p str, name: &str, folder_name: &str) -> Option<&'p str> {
    let starts =
        matches!(name, "eboot.bin") && folder_name == "usrdir" || extension(name) == "scummvm";
    starts.then_some(path)
}

fn is_program(name: &str) -> bool {
    matches!(extension(name).as_str(), "exe" | "com" | "bat") || name == "dosbox.conf"
}

/// The folder itself and those above it, without the root.
fn ancestors(folder: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(folder), |folder| Some(parent(folder)))
        .take_while(|folder| !folder.is_empty())
}
