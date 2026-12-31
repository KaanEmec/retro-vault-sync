//! Renders the list files of one export.
//!
//! The formats have modules of their own. Here is what the rule files add: which list is in
//! use, when one is needed at all, and which values go into other files.

mod emulator;
mod game_lists;
mod handheld;
mod kept;
mod place;
mod steam;
#[cfg(test)]
mod tests;

pub use emulator::{Offer, console_refuses, offer, set_choice, written_after};
pub use game_lists::{
    GameList, ListFile, NoPlace, list_place, render_game_lists, switch_on, switched_on,
};
pub use kept::{Kept, kept};
pub(crate) use place::shown;
pub use place::{listed_as, media_place, place};

use crate::gamelist::{self, Dialect};
use crate::model::{ChangedThere, Choices, ExportGame, Field, Note, Rendered};
use crate::playlist::{self, is_windows};
use crate::rules::{Target, Writer};
use std::collections::{BTreeMap, HashMap};

/// What is at the destination now. Paths are relative to the export root, with `/`.
pub struct Destination<'a> {
    /// The bytes of a file, or `None` when there is no such file. If a file is there and can't
    /// be read, the export has to stop, because the list would lose what is in it.
    pub read: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// Names of the files directly in a folder.
    pub files: &'a dyn Fn(&str) -> Vec<String>,
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum WriteError {
    /// Only lists with absolute paths need it.
    #[error("{target} needs to know what the device calls the exported folder, such as {example}")]
    DeviceRoot { target: String, example: &'static str, why: Option<&'static str> },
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
/// `choices` are the emulators chosen for whole consoles, and what the last export wrote. A
/// game's own choice is in its fields and comes first on the device.
///
/// Codes of the notes: `emulator-changed-there`, `emulator-left-out`, `not-started`,
/// `own-command`, `settings-file-missing`, `shared-picture`, `shared-title`, `title-shortened`.
pub fn render(
    target: &Target,
    root_on_device: Option<&str>,
    launch_command: Option<&str>,
    games: &[ExportGame],
    choices: &Choices,
    destination: &Destination,
) -> Result<Rendered, WriteError> {
    let root = device_root(target, root_on_device, has_whole_paths(target))?;
    let mut games = games.to_vec();
    games.sort_by(|a, b| (&a.folder, &a.system, &a.entry).cmp(&(&b.folder, &b.system, &b.entry)));
    let mut out = Output::new(target, destination);
    let command = match target.writer {
        Writer::SteamRomManager => Some(steam::launch(target, &root, launch_command, &out)?),
        _ => None,
    };
    for game in &mut games {
        if let Some(problem) = emulator::check(target, game) {
            out.note("emulator-left-out", &place(target, &target.roms.path, game), game, problem);
        }
    }
    out.consoles = emulator::settle(&mut out, &mut games, choices);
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
        Writer::Folders => {}
    }
    out.settings(&games);
    let Output { files, unreadable, notes, emulators, emulator_files, changed_there, .. } = out;
    Ok(Rendered {
        files: files.into_iter().collect(),
        unreadable,
        notes,
        emulators,
        emulator_files,
        changed_there,
    })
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
    match (target.writer, device_root(target, root_on_device, has_whole_paths(target))) {
        (Writer::SteamRomManager, Ok(root)) => {
            steam::settle_titles(target, &root, destination, games)
        }
        _ => Vec::new(),
    }
}

/// Whether the lists of the consoles name each game with its whole path on the device.
fn has_whole_paths(target: &Target) -> bool {
    matches!(target.writer, Writer::Playlist | Writer::SteamRomManager)
}

/// The export root as the device names it, or nothing when `needed` is false.
fn device_root(target: &Target, given: Option<&str>, needed: bool) -> Result<String, WriteError> {
    if !needed {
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
        // Steam on any computer.
        (|root| is_windows(root) || root.starts_with('/'), "/home/ada")
    } else {
        (|root| root.starts_with('/'), "/home/ada")
    };
    let error = |why| WriteError::DeviceRoot { target: target.name.clone(), example, why };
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
    Ok(root.to_string())
}

/// The files made so far. Two consoles can share a list, so later ones read what earlier ones
/// made.
struct Output<'a> {
    target: &'a Target,
    destination: &'a Destination<'a>,
    /// The settled choices for whole consoles, by folder. An empty one takes it back.
    consoles: BTreeMap<String, String>,
    files: BTreeMap<String, Vec<u8>>,
    unreadable: Vec<String>,
    notes: Vec<Note>,
    emulators: BTreeMap<String, String>,
    emulator_files: BTreeMap<String, String>,
    changed_there: Vec<ChangedThere>,
}

impl<'a> Output<'a> {
    fn new(target: &'a Target, destination: &'a Destination<'a>) -> Self {
        Output {
            target,
            destination,
            consoles: BTreeMap::new(),
            files: BTreeMap::new(),
            unreadable: Vec::new(),
            notes: Vec::new(),
            emulators: BTreeMap::new(),
            emulator_files: BTreeMap::new(),
            changed_there: Vec::new(),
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

    /// The file that a game's own emulator choice goes into.
    fn game_place(&self, game: &ExportGame) -> Option<String> {
        let rule = self.target.field(Field::Emulator)?;
        rule.file.clone().or_else(|| self.active_list(game))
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
        let label = match target.console_emulator.as_deref() {
            Some("list") => self.consoles.get(folder).cloned(),
            _ => None,
        };
        let list = gamelist::render(target, folder, games, old.as_deref());
        let list = match label {
            Some(label) => list.and_then(|list| gamelist::with_alternative_emulator(&list, &label)),
            None => list,
        };
        match list {
            Ok(list) => self.put(path, list),
            Err(_) => self.leave_alone(path),
        }
    }

    /// Choices for whole consoles that the target doesn't take.
    fn left_out(&mut self, path: &str, problems: Vec<String>) {
        self.notes.extend(problems.into_iter().map(|text| Note {
            code: "emulator-left-out".into(),
            path: Some(path.into()),
            text,
        }));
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

    /// Emulator choices that the target keeps in settings files instead of the list.
    fn settings(&mut self, games: &[&ExportGame]) {
        let target = self.target;
        let mut files: BTreeMap<&str, BTreeMap<String, String>> = BTreeMap::new();
        if let Some(path) = target.field(Field::Emulator).and_then(|rule| rule.file.as_deref()) {
            files.entry(path).or_default().extend(emulator::settings(target, games));
        }
        if let Some(path) = target.console_emulator.as_deref().filter(|path| *path != "list") {
            let lines = emulator::console_settings(target, &self.consoles);
            files.entry(path).or_default().extend(lines);
        }
        for (path, values) in files {
            if values.values().all(String::is_empty) && self.read(path).is_none() {
                continue;
            }
            let Some(old) = self.read(path) else {
                // The launcher makes this file with its own defaults, but only when it is missing.
                let text = format!(
                    "Start {} once. Then its emulator choices can be written.",
                    target.name
                );
                let path = Some(path.into());
                self.notes.push(Note { code: "settings-file-missing".into(), path, text });
                continue;
            };
            let new = match path.ends_with(".conf") {
                // Nothing to read in it, and it stays as it is.
                _ if values.is_empty() => Some(old),
                true => Some(emulator::set_lines(&old, &values)),
                false => emulator::set_strings(&old, &values),
            };
            match new {
                Some(new) => self.put(path.into(), new),
                None => self.leave_alone(path.into()),
            }
        }
    }
}
