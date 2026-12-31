//! The list for Steam ROM Manager's Manual parser. Steam's own files are never written: Steam ROM
//! Manager makes the shortcuts out of the list.
//!
//! Options: `launcher` is a program of a setup such as EmuDeck, below the export root, and
//! `launcher-options` what comes after it. When the destination has that program, it starts the
//! games. Otherwise the person names one.

use super::{Destination, Output, WriteError, place};
use crate::model::{ExportGame, Field, Note};
use crate::players;
use crate::playlist::is_windows;
use crate::rules::Target;
use crate::steam_srm::{self, Command, Entry, Unfit};
use crate::systems;

/// The command that starts the games: the person's, or that of the setup at the destination.
pub(super) fn launch(
    target: &Target,
    root: &str,
    given: Option<&str>,
    out: &Output,
) -> Result<Command, WriteError> {
    let error = |why| WriteError::LaunchCommand {
        target: target.name.clone(),
        example: example(root),
        why,
    };
    if let Some(given) = given {
        return Command::parse(given).map_err(|why| error(Some(why)));
    }
    let setup = target.options.get("launcher").filter(|launcher| {
        let (folder, name) = launcher.rsplit_once('/').unwrap_or(("", launcher));
        (out.destination.files)(folder).iter().any(|file| file == name)
    });
    match setup {
        Some(launcher) => Ok(Command {
            program: on_device(root, launcher),
            arguments: target.options.get("launcher-options").cloned().unwrap_or_default(),
        }),
        None => Err(error(None)),
    }
}

/// A command that fits the computer, to show to the person.
pub(super) fn example(root: &str) -> &'static str {
    match is_windows(root) {
        true => r#""C:\RetroArch-Win64\retroarch.exe" -L {core} {file}"#,
        false => "/usr/bin/retroarch -L {core} {file}",
    }
}

/// A path below the export root as the computer with the launcher names it.
pub(super) fn on_device(root: &str, path: &str) -> String {
    let path = format!("{}/{path}", root.trim_end_matches(['/', '\\']));
    if is_windows(root) { path.replace('/', "\\") } else { path }
}

/// The game's file as the computer with Steam names it. Its entry in the list holds it.
fn file(target: &Target, root: &str, game: &ExportGame) -> String {
    on_device(root, &format!("{}/{}", place(target, &target.roms.path, game), game.entry))
}

/// Titles of their own for the games, and those that the list has where they still are.
pub(super) fn settle_titles(
    target: &Target,
    root: &str,
    destination: &Destination,
    games: &mut [&mut ExportGame],
) -> Vec<Note> {
    let Some(first) = games.first() else { return Vec::new() };
    let list =
        target.lists.first().and_then(|list| (destination.read)(&place(target, list, first)));
    let listed = list.map(|bytes| steam_srm::titles_by_file(&bytes)).unwrap_or_default();
    let changed = steam_srm::unique_titles(games, |game| {
        listed.get(&file(target, root, game)).map(String::as_str)
    });
    let notes = changed.into_iter().map(|(index, title)| {
        let game = &games[index];
        let folder = place(target, &target.roms.path, game);
        Note {
            code: "shared-title".into(),
            path: Some(format!("{folder}/{}", game.entry).into()),
            text: format!("Another game has or had the same title, so Steam shows {title}."),
        }
    });
    notes.collect()
}

/// The short name of the RetroArch core that the target's table names for the console.
pub(super) fn core(target: &Target, system: &str) -> Option<&'static str> {
    let row = systems::folders(&target.folders)?.for_system(system)?;
    players::emulator_id(system, row.default_emulator)?.strip_prefix("libretro/")
}

/// One list for all consoles. Titles were made unique before the pictures got their names.
pub(super) fn list(out: &mut Output, root: &str, command: &Command, games: &[&ExportGame]) {
    let target = out.target;
    let Some(path) = games.first().and_then(|game| out.active_list(game)) else { return };
    let mut games: Vec<ExportGame> = games.iter().map(|game| (*game).clone()).collect();
    games.retain(|game| game.fields.get(&Field::Hidden).is_none_or(|hidden| hidden != "true"));
    let mut titled: Vec<&mut ExportGame> = games.iter_mut().collect();
    out.notes.extend(settle_titles(target, root, out.destination, &mut titled));
    let folder = |game: &ExportGame| place(target, &target.roms.path, game);
    let (mut entries, mut listed) = (Vec::new(), Vec::new());
    for game in &games {
        let file = file(target, root, game);
        let core = core(target, &game.system);
        match command.options(&file, core, is_windows(root)) {
            Ok(options) => {
                let title = steam_srm::title_of(game);
                entries.push(Entry { title, program: command.program.clone(), options, file });
                listed.push(game);
            }
            Err(unfit) => {
                let why = match unfit {
                    Unfit::NoCore => "No RetroArch core is known for this console",
                    Unfit::TooLong => "Its path is too long for Steam",
                    Unfit::Quote => "Its path has a quote, which Steam's command can't hold",
                };
                let text = format!("{why}, so it isn't in the list for Steam ROM Manager.");
                out.note("not-started", &folder(game), game, text);
            }
        }
    }
    let old = out.read(&path);
    let Ok(list) = steam_srm::render(&entries, old.as_deref()) else {
        return out.leave_alone(path);
    };
    for index in list.own_command {
        let text = "The list starts this game with another command, which stays. Delete the \
                    game's entry in the list to have the export write it again."
            .to_string();
        out.note("own-command", &folder(listed[index]), listed[index], text);
    }
    for index in list.shared_title {
        let text = "Another game in the list has the same title and program. Steam ROM Manager \
                    adds only the first."
            .to_string();
        out.note("shared-title", &folder(listed[index]), listed[index], text);
    }
    out.put(path, list.bytes);
}
