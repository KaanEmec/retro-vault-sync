//! Renders the list files of one export.
//!
//! The formats have modules of their own. Here is what the rule files add: which list is in
//! use, when one is needed at all, and which values go into other files.

mod attract;
mod emulator;
mod handheld;
mod kept;
mod pegasus;
mod place;
mod retrofe;
mod steam;
#[cfg(test)]
mod tests;

pub use kept::{Kept, kept};
pub(crate) use place::shown;
pub use place::{media_place, place};

use crate::gamelist::{self, Dialect};
use crate::hyperspin::{self, Ini};
use crate::model::{ExportGame, Field, Note, Rendered};
use crate::paths::file_name;
use crate::playlist::{self, is_windows};
use crate::rules::{self, Target, Writer};
use std::collections::{BTreeMap, HashMap, HashSet};

/// What is at the destination now. Paths are relative to the export root, with `/`.
pub struct Destination<'a> {
    /// The bytes of a file, or `None` when there is no such file. If a file is there and can't
    /// be read, the export has to stop, because the list would lose what is in it.
    pub read: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// Names of the files directly in a folder.
    pub files: &'a dyn Fn(&str) -> Vec<String>,
    /// Whether the file that the export puts at the first path has the same bytes as the one
    /// that is at the second. False when nobody can say.
    pub same: &'a dyn Fn(&str, &str) -> bool,
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum WriteError {
    /// Only lists with absolute paths need it.
    #[error("{target} needs to know what the device calls the exported folder, such as {example}")]
    DeviceRoot { target: String, example: String, why: Option<&'static str> },
    /// The games need a program that starts them, and none is known.
    #[error("{target} needs the command that starts a game, such as {example}")]
    /// `why` says what was wrong with the command given.
    LaunchCommand { target: String, example: &'static str, why: Option<&'static str> },
}

/// Every list file of the target with these games in it, merged with what is there.
///
/// A list that needs no change is returned with the bytes it has. The order of `games` doesn't
/// matter. A disc that the launcher would list beside its playlist is a game with only
/// [`Field::Hidden`].
///
/// `root_on_device` is the export root as the device names it, such as `/storage/1A2B-3C4D`.
/// Pass `None` when nobody knows it. The rule file wins where it is always the same.
/// `launch_command` is the person's command that starts a game, for a target that needs one.
///
/// Codes of the notes: `display-missing`, `emulator-left-out`, `kept-line`, `listed-twice`,
/// `not-started`, `other-collection`, `other-folder`, `other-game`, `other-list`, `other-path`,
/// `own-command`, `own-menu`, `renamed-console`, `settings-file-missing`, `shared-entry`,
/// `shared-name`, `shared-picture`, `shared-title`, `title-shortened`, `unlisted-name`,
/// `unused-user-data`, `value-left-out`.
pub fn render(
    target: &Target,
    root_on_device: Option<&str>,
    launch_command: Option<&str>,
    games: &[ExportGame],
    destination: &Destination,
) -> Result<Rendered, WriteError> {
    let folder_list = pegasus::folder_list(target, destination);
    let root = match target.writer {
        // Only the folders in its settings are whole paths.
        Writer::Pegasus if folder_list.is_none() => String::new(),
        _ => device_root(target, root_on_device)?,
    };
    let mut games = games.to_vec();
    games.sort_by(|a, b| (&a.folder, &a.system, &a.entry).cmp(&(&b.folder, &b.system, &b.entry)));
    let mut out = Output::new(target, destination);
    let command = match target.writer {
        Writer::SteamRomManager => Some(steam::launch(target, &root, launch_command, &out)?),
        Writer::AttractMode => attract::launch(target, &root, launch_command, &out, &games)?,
        _ => None,
    };
    for game in &mut games {
        if let Some(problem) = emulator::check(target, game) {
            out.note("emulator-left-out", &place(target, &target.roms.path, game), game, problem);
        }
    }
    out.note_shared_pictures(&games);

    let games: Vec<&ExportGame> = games.iter().collect();
    let folders = games.chunk_by(|a, b| a.folder == b.folder);
    match target.writer {
        Writer::Gamelist => folders.for_each(|games| out.gamelist(games)),
        Writer::Playlist => games
            .chunk_by(|a, b| (&a.folder, &a.system) == (&b.folder, &b.system))
            .for_each(|games| out.playlist(&root, games)),
        Writer::ImgsFolder => folders.for_each(|games| handheld::imgs_folder(&mut out, games)),
        Writer::Minui => folders.for_each(|games| handheld::minui(&mut out, games)),
        Writer::Muos => folders.for_each(|games| handheld::muos(&mut out, games)),
        Writer::SteamRomManager => {
            let command = command.expect("made above for this writer");
            steam::list(&mut out, &root, &command, &games);
        }
        Writer::Hyperspin => folders.for_each(|games| {
            let is_elsewhere = out.note_other_games_folder(games[0]);
            let games = out.hyperspin(games, is_elsewhere);
            if let Some((path, names)) = out.flagged(&games, Field::Favorite) {
                out.add_names(path, &names);
            }
        }),
        Writer::Retrofe => folders.for_each(|games| retrofe::collection(&mut out, games)),
        Writer::AttractMode => {
            folders.for_each(|games| attract::console(&mut out, &root, command.as_ref(), games))
        }
        Writer::Pegasus => {
            folders.for_each(|games| pegasus::metadata(&mut out, games));
            if let Some(list) = folder_list {
                pegasus::add_folders(&mut out, &root, list, &games);
            }
        }
        Writer::Folders => {}
    }
    out.settings(&games);
    let Output { files, unreadable, notes, .. } = out;
    Ok(Rendered { files: files.into_iter().collect(), unreadable, notes })
}

/// Gives games their own titles where the target tells games apart by the title alone, and
/// keeps the titles that its list has. The engine calls it before the pictures get their names,
/// which follow the titles. Says which games changed.
pub fn settle_titles(
    target: &Target,
    root_on_device: Option<&str>,
    destination: &Destination,
    games: &mut [&mut ExportGame],
) -> Vec<Note> {
    match (target.writer, device_root(target, root_on_device)) {
        (Writer::SteamRomManager, Ok(root)) => {
            steam::settle_titles(target, &root, destination, games)
        }
        _ => Vec::new(),
    }
}

/// Whether a folder in a launcher's settings is `ours`, which is relative to the export root. On
/// the device the root can have any path, so only the end of an absolute one can be compared.
fn leads_to(written: &str, ours: &str) -> bool {
    let written = written.trim().replace('\\', "/").to_lowercase();
    let written = written.trim_start_matches("./").trim_end_matches('/');
    match written.strip_suffix(&ours.to_lowercase()) {
        // RocketLauncher writes a path from its own folder, which lies in the root.
        Some("" | "../") => true,
        Some(above) => above.ends_with('/') && (above.starts_with('/') || above.contains(':')),
        None => false,
    }
}

fn device_root(target: &Target, given: Option<&str>) -> Result<String, WriteError> {
    if !matches!(
        target.writer,
        Writer::Playlist | Writer::SteamRomManager | Writer::Pegasus | Writer::AttractMode
    ) {
        return Ok(String::new());
    }
    if let Some(root) = target.options.get("device-root") {
        return Ok(root.clone());
    }
    // The path of a card in this computer looks right, but means nothing on the device.
    let runs_on = |host: &str| target.runs_on.iter().any(|name| name == host);
    let (fits, example): (fn(&str) -> bool, _) = if runs_on("android") {
        (|root| root.starts_with("/storage/"), "/storage/1A2B-3C4D")
    } else if runs_on("windows") && target.runs_on.len() == 1 {
        (is_windows, r"D:\Games")
    } else if runs_on("windows") {
        // Steam or Pegasus on any computer.
        (|root| is_windows(root) || root.starts_with('/'), "/home/ada")
    } else {
        (|root| root.starts_with('/'), "/home/ada")
    };
    let example = target.options.get("device-example").map_or(example, String::as_str);
    let error = |why| WriteError::DeviceRoot {
        target: target.name.clone(),
        example: example.to_string(),
        why,
    };
    let root = given.filter(|root| fits(root)).ok_or(error(None))?;
    // Steam ROM Manager puts the program, which is below the root, in `"…"` for `sh`.
    let breaks: &[char] = match is_windows(root) {
        true => &['"'],
        false => &['"', '$', '`', '\\'],
    };
    if target.writer == Writer::SteamRomManager && root.contains(breaks) {
        return Err(error(Some(
            "Steam's command can't hold the characters \" $ ` \\ of this path.",
        )));
    }
    // Attract-Mode splits a setting with several folders there.
    if target.writer == Writer::AttractMode && root.contains(';') {
        return Err(error(Some(
            "Attract-Mode's settings can't hold the character ; of this path.",
        )));
    }
    Ok(root.to_string())
}

/// The files made so far. Two consoles can share a list, so later ones read what earlier ones
/// made.
struct Output<'a> {
    target: &'a Target,
    destination: &'a Destination<'a>,
    files: BTreeMap<String, Vec<u8>>,
    unreadable: Vec<String>,
    notes: Vec<Note>,
}

impl<'a> Output<'a> {
    fn new(target: &'a Target, destination: &'a Destination<'a>) -> Self {
        Output {
            target,
            destination,
            files: BTreeMap::new(),
            unreadable: Vec::new(),
            notes: Vec::new(),
        }
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.files.get(path).cloned().or_else(|| (self.destination.read)(path))
    }

    fn put(&mut self, path: String, bytes: Vec<u8>) {
        self.files.insert(path, bytes);
    }

    /// A list that can't be read stays as it is.
    fn leave_alone(&mut self, path: String) {
        if !self.unreadable.contains(&path) {
            self.unreadable.push(path);
        }
    }

    /// `folder` is the one that `game.entry` starts from.
    fn note(&mut self, code: &str, folder: &str, game: &ExportGame, text: String) {
        let path = Some(format!("{folder}/{}", game.entry).into());
        self.notes.push(Note { code: code.into(), path, text });
    }

    fn note_shared_pictures(&mut self, games: &[ExportGame]) {
        let mut first: HashMap<&str, &ExportGame> = HashMap::new();
        for game in games {
            let taken = game.media.iter().find_map(|(_, path)| {
                let other = *first.entry(path).or_insert(game);
                (!std::ptr::eq(other, game)).then_some(other)
            });
            if let Some(other) = taken {
                let folder = place(self.target, &self.target.roms.path, game);
                let text = format!("It shares its picture with {}.", other.entry);
                self.note("shared-picture", &folder, game, text);
            }
        }
    }

    /// The list that is in use. A new one in another place would hide it.
    fn active_list(&self, game: &ExportGame) -> Option<String> {
        let mut places = self.target.lists.iter().map(|list| place(self.target, list, game));
        places.clone().find(|path| self.read(path).is_some()).or_else(|| places.next())
    }

    fn gamelist(&mut self, games: &[&ExportGame]) {
        let (target, folder) = (self.target, &games[0].folder);
        let Some(path) = self.active_list(games[0]) else { return };
        let mut old = self.read(&path);
        let pending = self.pending_edits(games[0]);
        if let (Some(list), false) = (&old, pending.is_empty()) {
            let pending: Vec<&[u8]> = pending.iter().map(Vec::as_slice).collect();
            let dialect = Dialect::of(&target.product);
            // An error comes back when the list itself is rendered.
            old = gamelist::with_pending_edits(list, &pending, folder, dialect).ok().or(old);
        }
        match gamelist::render(target, folder, games, old.as_deref()) {
            Ok(list) => {
                self.put(path, list);
                self.user_data(games, old.as_deref());
            }
            Err(_) => self.leave_alone(path),
        }
    }

    /// The values that the target keeps in a file beside its list. A line there counts only for a
    /// game that the list has.
    fn user_data(&mut self, games: &[&ExportGame], list: Option<&[u8]>) {
        let target = self.target;
        let Some(file) = gamelist::user_data_file(target) else {
            return self.other_user_data(games[0]);
        };
        let path = place(target, file, games[0]);
        let old = self.read(&path);
        match gamelist::render_user_data(target, games, list, old.as_deref()) {
            Ok(new) if new.is_empty() && old.is_none() => {}
            Ok(new) => self.put(path.clone(), new),
            Err(_) => return self.leave_alone(path),
        }
        for game in games {
            let lost = game.fields.iter().filter(|(field, value)| {
                !matches!(value.as_str(), "" | "false")
                    && gamelist::has_no_form(target, game, **field)
            });
            let lost: Vec<String> =
                lost.map(|(field, _)| field.as_str().replace('_', " ")).collect();
            if !lost.is_empty() {
                let text = format!("{} can't hold its {}.", file_name(&path), lost.join(", "));
                self.note("value-left-out", &place(target, &target.roms.path, game), game, text);
            }
        }
    }

    /// The file of a newer version stays when an older one is chosen.
    fn other_user_data(&mut self, game: &ExportGame) {
        let target = self.target;
        let versions = rules::all().iter().filter(|other| other.product == target.product);
        let Some(file) = versions.filter_map(gamelist::user_data_file).next() else { return };
        let path = place(target, file, game);
        if self.read(&path).is_some_and(|old| !old.trim_ascii().is_empty()) {
            let text = format!(
                "{} doesn't use this file, so it stays as it is. After an update to a version that \
                 does, its favorites and play counts win over those in the list.",
                target.name
            );
            let code = "unused-user-data".into();
            self.notes.push(Note { code, path: Some(path.into()), text });
        }
    }

    /// Edits the launcher hasn't put into its list yet.
    fn pending_edits(&self, game: &ExportGame) -> Vec<Vec<u8>> {
        let folders = self.target.pending_edits.iter().map(|path| place(self.target, path, game));
        folders
            .flat_map(|folder| {
                let mut names = (self.destination.files)(&folder);
                names.retain(|name| name.to_ascii_lowercase().ends_with(".xml"));
                names.sort();
                names.into_iter().filter_map(move |name| self.read(&format!("{folder}/{name}")))
            })
            .collect()
    }

    fn playlist(&mut self, root: &str, games: &[&ExportGame]) {
        let Some(path) = self.active_list(games[0]) else { return };
        let (folder, name) = (&games[0].folder, place::database(games[0]));
        let old = self.read(&path);
        match playlist::render(self.target, root, folder, &name, games, old.as_deref()) {
            Ok(list) => self.put(path, list),
            Err(_) => self.leave_alone(path),
        }
    }

    /// The list of one console. Returns the games whose details are ours to write.
    fn hyperspin<'b>(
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
        let games = match is_elsewhere {
            true => self.without_theirs(games, &path),
            false => games.to_vec(),
        };
        match hyperspin::render(target, &games, self.read(&path).as_deref()) {
            Ok(list) => self.put(path, list),
            Err(_) => self.leave_alone(path),
        }
        games
    }

    /// When the launcher takes its games from another folder, an entry in the list is about a
    /// game there. One of ours with the same name can be another game.
    fn without_theirs<'b>(&mut self, games: &[&'b ExportGame], list: &str) -> Vec<&'b ExportGame> {
        let list = self.read(list).and_then(|list| hyperspin::read(&list).ok());
        let list = list.unwrap_or_default().entries;
        let theirs: HashSet<String> = list.iter().map(|game| game.name.to_lowercase()).collect();
        let is_theirs = |game: &&&ExportGame| {
            theirs.contains(&shown(self.target, &game.entry).stem.to_lowercase())
        };
        let (left, ours): (Vec<&ExportGame>, Vec<_>) = games.iter().partition(is_theirs);
        for game in left {
            let folder = place(self.target, &self.target.roms.path, game);
            let text = "The list has a game of this name from the other folder. Its details and \
                        its places in the lists stay as they are.";
            self.note("other-game", &folder, game, text.into());
        }
        ours
    }

    /// RocketLauncher's folders count where it has them, and otherwise HyperSpin's own. True when
    /// the games of the launcher are in another folder.
    fn note_other_games_folder(&mut self, game: &ExportGame) -> bool {
        let folder = &game.folder;
        let path = format!("RocketLauncher/Settings/{folder}/Emulators.ini");
        let theirs = self.read(&path).map(|ini| Ini::new(&ini).rocket_launcher_games());
        let theirs = theirs.filter(|folders| !folders.is_empty()).map(|folders| (path, folders));
        let own = || {
            let path = format!("Settings/{folder}.ini");
            let games = Ini::new(&self.read(&path)?).own_games()?;
            Some((path, vec![games]))
        };
        let Some((path, folders)) = theirs.or_else(own) else { return false };
        let ours = place(self.target, &self.target.roms.path, game);
        if folders.iter().any(|folder| leads_to(folder, &ours)) {
            return false;
        }
        let text = format!(
            "The settings of {folder} look for its games in {}, so {} doesn't start those that \
             go to {ours}.",
            folders.join(" and "),
            self.target.name
        );
        self.notes.push(Note { code: "other-folder".into(), path: Some(path.into()), text });
        true
    }

    /// The list for a flag, such as `favorites.txt`, and the names of the games that have it.
    fn flagged<'b>(&self, games: &[&'b ExportGame], flag: Field) -> Option<(String, Vec<&'b str>)> {
        let target = self.target;
        let path = target.field(flag).and_then(|rule| rule.file.as_ref())?;
        let is_set =
            |game: &&&'b ExportGame| game.fields.get(&flag).is_some_and(|value| value == "true");
        let names = games.iter().filter(is_set).map(|game| shown(target, &game.entry).stem);
        Some((place(target, path, games.first()?), names.collect()))
    }

    fn add_names(&mut self, path: String, names: &[&str]) {
        if names.is_empty() {
            return;
        }
        match hyperspin::add_names(&self.read(&path).unwrap_or_default(), names) {
            Some(list) => self.put(path, list),
            None => self.leave_alone(path),
        }
    }

    /// Emulator choices that the target keeps in its settings file instead of the list.
    fn settings(&mut self, games: &[&ExportGame]) {
        let rule = self.target.field(Field::Emulator).and_then(|rule| rule.file.as_ref());
        // One in each console folder is for user data.
        let Some(path) = rule.filter(|path| !path.contains("{folder}")) else { return };
        let values = emulator::settings(self.target, games);
        if values.values().all(String::is_empty) && self.read(path).is_none() {
            return;
        }
        match self.read(path) {
            Some(old) => self.put(path.clone(), emulator::set_lines(&old, &values)),
            // The device makes this file with its own defaults, but only when it is missing.
            None => self.notes.push(Note {
                code: "settings-file-missing".into(),
                path: Some(path.into()),
                text: "Start the device once. Then its emulator choices can be written.".into(),
            }),
        }
    }
}
