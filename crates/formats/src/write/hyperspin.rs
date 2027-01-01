//! The list of one HyperSpin console, which RetroFE has as well. An entry names its game by the
//! file name without type, so it can be about another file than ours.

use super::{Output, place, shown};
use crate::hyperspin::{self, Ini};
use crate::model::{ExportGame, Field, Note};
use crate::paths::file_stem;
use crate::read::hyperspin::{RocketLauncher, below, rocket_launcher};
use crate::rules::Writer;
use crate::systems;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Where the settings of HyperSpin or RocketLauncher look for the games of a console.
struct GamesFolders {
    settings: PathBuf,
    /// What relative folders start from.
    base: PathBuf,
    /// `None` when the settings can't be read.
    folders: Option<Vec<String>>,
}

impl Output<'_> {
    /// The list of one console. Returns the games whose details are ours to write.
    pub(super) fn hyperspin<'b>(
        &mut self,
        games: &[&'b ExportGame],
        is_elsewhere: bool,
    ) -> Vec<&'b ExportGame> {
        let target = self.target;
        let mut first: HashMap<String, &ExportGame> = HashMap::new();
        for game in games {
            let name = shown(target, &game.entry).stem.to_lowercase();
            let other = *first.entry(name).or_insert(game);
            if !std::ptr::eq(other, *game) {
                let folder = place(target, &target.roms.path, game);
                let name = &target.name;
                let text = format!(
                    "{name} tells games apart by the name without the type, so it shares an entry \
                     with {}.",
                    other.entry
                );
                self.note("shared-name", &folder, game, text);
            }
        }
        let Some(path) = self.active_list(games[0]) else { return games.to_vec() };
        let games = self.without_theirs(games, &path, is_elsewhere);
        match hyperspin::render(target, &games, self.read(&path).as_deref()) {
            Ok(list) => self.put(path, list),
            Err(_) => self.leave_alone(path),
        }
        games
    }

    /// Leaves out the games whose entry is about another game with the same name: one in the
    /// folder that the launcher takes its games from, or another file beside ours. In HyperSpin a
    /// game can also lie in a folder of its own name.
    fn without_theirs<'b>(
        &mut self,
        games: &[&'b ExportGame],
        list: &str,
        is_elsewhere: bool,
    ) -> Vec<&'b ExportGame> {
        let target = self.target;
        let list = self.read(list).and_then(|list| hyperspin::read(&list).ok());
        let list = list.unwrap_or_default().entries;
        let listed: HashSet<String> = list.iter().map(|game| game.name.to_lowercase()).collect();
        let text = target.field(Field::Description).and_then(|rule| rule.file.as_ref());
        let types = systems::game_types(&games[0].system);
        // The files that start games in a folder, by their names without type.
        let mut there: HashMap<String, HashMap<String, Vec<String>>> = HashMap::new();
        let mut ours = Vec::new();
        for &game in games {
            let shown = shown(target, &game.entry);
            let name = shown.stem.to_lowercase();
            let has_text =
                || text.is_some_and(|text| self.read(&place(target, text, game)).is_some());
            if !listed.contains(&name) && !has_text() {
                ours.push(game);
                continue;
            }
            let root = place(target, &target.roms.path, game);
            let folder = match shown.dir {
                "" => root.clone(),
                dir => format!("{root}/{dir}"),
            };
            let our_path = format!("{folder}/{}", shown.name);
            let own_folder = format!("{folder}/{}", shown.stem);
            let mut other_in = |folder: String| {
                let files = there.entry(folder).or_insert_with_key(|folder| {
                    let mut files: HashMap<String, Vec<String>> = HashMap::new();
                    for file in (self.destination.files)(folder) {
                        if types.contains(&*crate::paths::extension(&file)) {
                            let path = format!("{folder}/{file}");
                            files.entry(file_stem(&file).to_lowercase()).or_default().push(path);
                        }
                    }
                    files
                });
                let is_other = |path: &&String| {
                    !path.eq_ignore_ascii_case(&our_path)
                        && !(self.destination.is_ours)(path)
                        && !(self.destination.same)(&format!("{root}/{}", game.entry), path)
                };
                files.get(&name).into_iter().flatten().find(is_other).cloned()
            };
            let mut other = other_in(folder);
            // With files of ours in it, it is the folder of this same game.
            let holds_ours = (self.destination.files)(&own_folder)
                .iter()
                .any(|file| (self.destination.is_ours)(&format!("{own_folder}/{file}")));
            if other.is_none() && !holds_ours && target.writer == Writer::Hyperspin {
                other = other_in(own_folder);
            }
            let why = match other {
                _ if is_elsewhere => "from the other folder".to_string(),
                Some(other) => format!("for {}", &other[root.len() + 1..]),
                None => {
                    ours.push(game);
                    continue;
                }
            };
            let text = format!(
                "There is an entry of this name {why}. Its details and its places in the lists \
                 stay as they are."
            );
            self.note("other-game", &root, game, text);
        }
        ours
    }

    /// True when the games of the launcher are in another folder, or when nobody can say.
    pub(super) fn note_other_games_folder(&mut self, game: &ExportGame) -> bool {
        let Some(GamesFolders { settings, base, folders }) = self.games_folders(&game.folder)
        else {
            return false;
        };
        let root = self.destination.root;
        let ours = place(self.target, &self.target.roms.path, game);
        let (folder, name) = (&game.folder, &self.target.name);
        let text = match folders {
            Some(folders) if folders.iter().any(|one| leads_to(one, &base, root, &ours)) => {
                return false;
            }
            Some(folders) => format!(
                "The settings of {folder} look for its games in {}, so {name} doesn't start those \
                 that go to {ours}.",
                folders.join(" and ")
            ),
            None => format!(
                "The settings of {folder} in {} can't be read, so nobody can say whether {name} \
                 starts the games that go to {ours}.",
                settings.display()
            ),
        };
        let path = settings.strip_prefix(root).unwrap_or(&settings).to_path_buf();
        self.notes.push(Note { code: "other-folder".into(), path: Some(path), text });
        true
    }

    /// RocketLauncher's folders count where it has them, and otherwise HyperSpin's own.
    fn games_folders(&self, console: &str) -> Option<GamesFolders> {
        let root = self.destination.root;
        let launcher = rocket_launcher(root, &[]);
        if let RocketLauncher::Here(base) = &launcher
            && let Some(settings) = below(base, &format!("Settings/{console}/Emulators.ini"))
        {
            let ini = std::fs::read(&settings).ok().map(|ini| Ini::new(&ini));
            let folders = ini.map(|ini| ini.rocket_launcher_games());
            if folders.as_ref().is_none_or(|folders| !folders.is_empty()) {
                return Some(GamesFolders { settings, base: base.clone(), folders });
            }
        }
        let settings = format!("Settings/{console}.ini");
        let own = self.read(&settings).and_then(|ini| Ini::new(&ini).own_games());
        match (own, launcher) {
            (Some(own), _) => {
                let folders = Some(vec![own]);
                Some(GamesFolders { settings: root.join(settings), base: root.into(), folders })
            }
            (None, RocketLauncher::Away(settings)) => {
                Some(GamesFolders { settings, base: root.into(), folders: None })
            }
            (None, _) => None,
        }
    }
}

/// Whether a folder in a launcher's settings is `ours`, which is relative to the export `root`. A
/// relative one starts from `base`. On the device the root can have another path, so of an absolute
/// one only the end is compared, with the name of the root when that is known.
pub(super) fn leads_to(written: &str, base: &Path, root: &Path, ours: &str) -> bool {
    let written = written.trim().replace('\\', "/");
    if !written.starts_with('/') && !written.contains(':') {
        let ours = parts(root, ours);
        return ours.is_some() && parts(base, &written) == ours;
    }
    let (written, ours) = (written.trim_end_matches('/').to_lowercase(), ours.to_lowercase());
    let Some(above) = written.strip_suffix(&ours) else { return false };
    match root.file_name() {
        Some(name) => above.ends_with(&format!("/{}/", name.to_string_lossy().to_lowercase())),
        None if root.as_os_str().is_empty() => above.ends_with('/'),
        // The top of a drive, which can have another letter there.
        None => above.ends_with('/') && Path::new(above).parent().is_none(),
    }
}

/// The names on the way to a folder in lower case. `None` when it leads out of what is known.
fn parts(base: &Path, inside: &str) -> Option<Vec<String>> {
    let path = format!("{}/{inside}", base.display()).to_lowercase();
    let mut parts = Vec::new();
    for part in path.split(['/', '\\']).filter(|part| !matches!(*part, "" | ".")) {
        match part {
            ".." => drop(parts.pop()?),
            name => parts.push(name.to_string()),
        }
    }
    Some(parts)
}
