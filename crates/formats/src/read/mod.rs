//! One reader per family of launchers, and one for Skyscraper's cache. Each has `read(&Found)`.
//!
//! A reader returns what the product's own files say. It doesn't group discs, and it doesn't
//! invent entries for games that no list mentions: the engine finds those itself.
pub mod attract;
mod card;
pub mod daijisho;
pub mod database;
pub mod emulationstation;
pub mod es_de;
pub mod folders;
pub mod handheld;
pub(crate) mod hyperspin;
pub mod launchbox;
pub mod lutris;
pub mod minui;
pub mod muos;
pub mod openemu;
pub mod pegasus;
pub mod retroarch;
mod retrofe;
pub mod skyscraper_cache;

use crate::detect::Found;
use crate::gamelist::{self, Dialect, List};
use crate::model::{Field, Note, SettingsFile, SourceEntry, SourceLibrary, SourceSystem};
use crate::paths::is_on_unknown_server;
use crate::romm;
use crate::rules::{self, Target};
use crate::systems;
use std::collections::HashMap;
use std::fs::{self, File, FileType};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ReadError {
    #[error("{name} is recognised, but the app can't read it yet")]
    NotYet { name: String },
    #[error("{}: {problem}", path.display())]
    Unreadable { path: PathBuf, problem: String },
    /// The settings name a folder that isn't on this computer. Put the answer into
    /// [`Found::moved`] with `configured` as the key, and read again. One answer is usually
    /// enough, because it says where the folders beside it are too.
    #[error("the {holds} folder {configured:?} from the settings isn't on this computer")]
    FolderMissing {
        /// `games` or `artwork`. Artwork can be left out with an empty path as the answer.
        holds: &'static str,
        configured: String,
        /// A folder that is probably meant.
        suggestion: Option<PathBuf>,
        /// Where the configured folder really is, when it is here behind a link.
        link_to: Option<PathBuf>,
        /// How many games are there, when the rest of the library can come in without them. An
        /// empty path as the answer leaves them out. `None`: the library needs this folder.
        games: Option<usize>,
    },
}

type Reader = fn(&Found) -> Result<SourceLibrary, ReadError>;

/// The reader of a product, or `None` when the app only recognises it.
fn reader(product: &str) -> Option<Reader> {
    Some(match product {
        "es-de" | "emudeck" | "retrodeck" => es_de::read,
        "daijisho" => daijisho::read,
        "folders" | "es-de-roms" => folders::read,
        "emulationstation" | "gamelists" | "retropie" | "batocera" | "knulli" | "retrobat"
        | "recalbox" | "arkos" | "darkos" | "rocknix" | "amberelec" | "emuelec" => {
            emulationstation::read
        }
        "onion" | "miyoo-stock" | "trimui" | "crossmix" | "spruceos" | "allium" | "koriki"
        | "anbernic-stock" | "garlicos" => handheld::read,
        "minui" | "nextui" | "myminui" | "pakui" | "cannoli" => minui::read,
        "muos" => muos::read,
        "hyperspin" => hyperspin::read,
        "retrofe" | "coinops" => retrofe::read,
        "attract-mode" => attract::read,
        // The caller reads their databases, and `database::read_tables` the rest.
        "openemu" => openemu::read,
        "lutris" => lutris::read,
        "launchbox" => launchbox::read,
        "pegasus" => pegasus::read,
        "retroarch" | "lakka" | "ludo" => retroarch::read,
        "skyscraper-cache" => skyscraper_cache::read,
        _ => return None,
    })
}

pub fn can_read(product: &str) -> bool {
    reader(product).is_some()
}

/// Reads a recognised library. It never writes.
pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let Some(read) = reader(&found.product) else {
        return Err(ReadError::NotYet { name: found.name.clone() });
    };
    let mut library = read(found)?;
    let mut folders: Vec<PathBuf> =
        targets(found).filter_map(|t| Some(found.root.join(t.retroarch.as_ref()?))).collect();
    folders.sort();
    folders.dedup();
    // The engine picks the files worth keeping, so naming the folder is enough.
    library.settings.extend(folders.into_iter().filter(|folder| folder.is_dir()).map(|path| {
        let (emulator, kind) = ("retroarch".into(), "settings".into());
        SettingsFile { path, emulator, kind, system: None, entry_key: None }
    }));
    Ok(library)
}

/// The rules that fit a recognised library.
fn targets(found: &Found) -> impl Iterator<Item = &'static Target> {
    rules::all().iter().filter(|target| match found.targets.is_empty() {
        true => target.product == found.product,
        false => found.targets.contains(&target.id),
    })
}

/// Largest list or settings file that is read. Real ones have a few megabytes.
pub const MAX_TEXT: u64 = 256 * 1024 * 1024;

/// Where a server looks for games, by its own settings in `root`. `None` for other products. The
/// error says why games can't go there.
pub fn server_layout(root: &Path, product: &str) -> Option<Result<romm::Layout, String>> {
    (product == "romm").then(|| romm::Layout::read(root))
}

/// A whole small file, or a sentence that says why not.
pub(crate) fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_TEXT {
        return Err(format!("{size} bytes are too many for this kind of file"));
    }
    fs::read(path).map_err(|e| e.to_string())
}

/// The type of a picture by its content, for launchers that give it no name with one.
pub fn picture_type(path: &Path) -> Option<&'static str> {
    let mut start = Vec::new();
    File::open(path).ok()?.take(12).read_to_end(&mut start).ok()?;
    Some(match start[..] {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xff, 0xd8, 0xff, ..] => "jpg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'B', b'M', ..] => "bmp",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => "webp",
        _ => return None,
    })
}

pub(crate) fn note(code: &str, path: &Path, text: impl Into<String>) -> Note {
    Note { code: code.into(), path: Some(path.to_path_buf()), text: text.into() }
}

/// Two games of a list can start the same file, such as a disc that is also a game of its own. The
/// first one leads.
fn same_files(entries: &[SourceEntry]) -> Vec<Note> {
    let title = |entry: &SourceEntry| {
        entry.fields.get(&Field::Title).cloned().unwrap_or_else(|| entry.key.clone())
    };
    let mut seen: HashMap<&Path, &SourceEntry> = HashMap::new();
    let mut notes = Vec::new();
    for entry in entries {
        if let Some(first) = seen.get(&*entry.path) {
            let (one, other) = (title(first), title(entry));
            let mut text =
                format!("{one} and {other} start the same file, so they come in as one game");
            if first.folder != entry.folder {
                text += &format!(" of {}, not of {}", first.folder, entry.folder);
            } else if let (Some(leads), Some(other)) = (&first.system, &entry.system)
                && leads != other
            {
                text += &format!(", with the console of {one}");
            }
            text += ".";
            notes.push(note("same-file", &entry.path, text));
        } else {
            seen.insert(&entry.path, entry);
        }
    }
    notes
}

/// Whether a path of a list or the settings leads to a server on which the person chose no folder.
/// Ask this before the disk, which would contact the server.
pub(crate) fn is_on_foreign_server(found: &Found, path: &Path) -> bool {
    let chosen = found.moved.values().map(PathBuf::as_path).chain([&*found.root, &*found.chosen]);
    is_on_unknown_server(path, chosen.filter_map(|folder| folder.ancestors().last()))
}

/// Whether a folder is where a person keeps everything: the home folder or one above it, or one
/// such as `Downloads` on any drive. A program that a launcher starts there is no reason to take
/// the whole folder.
pub(crate) fn is_personal(folder: &Path) -> bool {
    // A home folder of another computer, or a copy. A game can have its own `Music`.
    is_personal_by_name(folder)
        || ["Downloads", "Desktop"].iter().any(|known| folder.join(known).is_dir())
}

/// The same without a look into the folder.
fn is_personal_by_name(folder: &Path) -> bool {
    // macOS says Movies for Videos.
    let known = ["Downloads", "Documents", "Desktop", "Pictures", "Music", "Videos", "Movies"];
    let name = folder.file_name().unwrap_or_default();
    std::env::home_dir().is_some_and(|home| home.starts_with(folder))
        || known.iter().any(|known| name.eq_ignore_ascii_case(known))
}

/// Names and paths of the folders in a folder, sorted, without hidden ones.
pub(crate) fn folders_in(folder: &Path) -> Vec<(String, PathBuf)> {
    let is_folder = |kind: &FileType, path: &Path| match kind.is_symlink() {
        true => path.is_dir(),
        false => kind.is_dir(),
    };
    let all = kinds(folder).filter(|(_, path, kind)| is_folder(kind, path));
    all.map(|(name, path, _)| (name, path)).collect()
}

/// Names and paths of the files in a folder, sorted, without hidden ones.
pub(crate) fn files_in(folder: &Path) -> Vec<(String, PathBuf)> {
    let is_file = |kind: &FileType, path: &Path| match kind.is_symlink() {
        true => path.is_file(),
        false => kind.is_file(),
    };
    let all = kinds(folder).filter(|(_, path, kind)| is_file(kind, path));
    all.map(|(name, path, _)| (name, path)).collect()
}

fn children(folder: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    kinds(folder).map(|(name, path, _)| (name, path))
}

/// With what each one is. The listing says that itself, while asking for each path opens every
/// file on Windows.
fn kinds(folder: &Path) -> impl Iterator<Item = (String, PathBuf, FileType)> {
    let children = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found: Vec<_> = children
        .filter_map(|child| {
            let name = child.file_name().to_string_lossy().into_owned();
            Some((name, child.path(), child.file_type().ok()?))
        })
        .filter(|(name, ..)| !name.starts_with('.'))
        .collect();
    found.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    found.into_iter()
}

/// Whether a console folder has more in it than what ES-DE and EmuDeck put into every one.
fn holds_games(folder: &Path) -> bool {
    let generated = ["systeminfo.txt", "metadata.txt", "noload.txt"];
    children(folder).any(|(name, path)| path.is_dir() || !generated.contains(&name.as_str()))
}

/// Reads one `gamelist.xml`. A broken one becomes a note, and its games still come in without
/// their details.
pub(crate) fn game_list(path: &Path, dialect: &Dialect, notes: &mut Vec<Note>) -> Option<List> {
    let list = read_file(path)
        .and_then(|bytes| gamelist::read(&bytes, dialect).map_err(|e| e.to_string()));
    list.map_err(|problem| notes.push(note("broken-list", path, problem))).ok()
}

/// A list entry as a source entry, without its media. Entries the launcher skips itself become
/// notes. An entry without a file comes back with a note: its path isn't there.
pub(crate) fn from_list(
    entry: &gamelist::Entry,
    system: &SourceSystem,
    notes: &mut Vec<Note>,
) -> Option<SourceEntry> {
    if entry.superseded {
        return None;
    }
    // An absolute path replaces the system folder here.
    let mut path = system.path.join(&entry.file);
    if entry.ignored {
        let text = "The launcher skips this entry because of the way its path is written.";
        notes.push(note("ignored-entry", &path, text));
        return None;
    }
    // The disk isn't asked about a path outside, which can be on a server.
    if (key(system, &path).is_none() || !path.exists())
        && let Some(here) = on_this_computer(&entry.file, system)
    {
        path = here;
    }
    let Some(key) = key(system, &path) else {
        let text = "The list names a game outside its console folder.";
        notes.push(note("entry-outside", &path, text));
        return None;
    };
    if !path.exists() {
        notes.push(note("entry-without-file", &path, "The list names a game that isn't there."));
    }
    Some(SourceEntry {
        key,
        folder: system.folder.clone(),
        path,
        fields: entry.fields.clone(),
        raw: entry.raw.clone(),
        extra: entry.extra.clone(),
        ..SourceEntry::default()
    })
}

/// `psx/Sea/Voyage.chd`, or `None` for a path that isn't in the folder of the system.
pub(crate) fn key(system: &SourceSystem, path: &Path) -> Option<String> {
    let inside = path.strip_prefix(&system.path).ok()?;
    let mut key = system.folder.clone();
    for part in inside.components() {
        let Component::Normal(name) = part else { return None };
        key = format!("{key}/{}", name.to_string_lossy());
    }
    (key != system.folder).then_some(key)
}

/// `/home/deck/ROMs/psx/Sea/Voyage.chd` from another computer is `Sea/Voyage.chd` in the `psx`
/// folder here, if that file exists.
fn on_this_computer(written: &str, system: &SourceSystem) -> Option<PathBuf> {
    let parts: Vec<&str> = written.split(['/', '\\']).collect();
    let after = |(at, name): (usize, &&str)| {
        name.eq_ignore_ascii_case(&system.folder)
            .then(|| system.path.join(parts[at + 1..].iter().collect::<PathBuf>()))
    };
    parts.iter().enumerate().filter_map(after).find(|path| *path != system.path && path.exists())
}

/// If `/home/deck/ROMs` is now `/Volumes/Card/ROMs`, then `/home/deck` is `/Volumes/Card`,
/// and that also says where `/home/deck/media` is.
pub(crate) fn carry(old: &str, new: &Path, configured: &str) -> Option<PathBuf> {
    let (mut old, mut new) = (parts(old), new.to_path_buf());
    while let (Some(last), Some(name)) = (old.last(), new.file_name())
        && *last == name.to_string_lossy()
    {
        old.pop();
        new.pop();
    }
    let configured = parts(configured);
    let rest = configured.strip_prefix(old.as_slice()).filter(|_| !old.is_empty())?;
    Some(new.join(rest.iter().collect::<PathBuf>()))
}

pub(crate) fn parts(path: &str) -> Vec<&str> {
    path.split(['/', '\\']).filter(|part| !part.is_empty()).collect()
}

/// The console of a folder, by the names of the targets that fit the library. `None` when they
/// disagree or the folder is used for several consoles, so that the person can be asked.
pub(crate) fn system_of(found: &Found, folder: &str) -> Option<String> {
    let mut consoles: Vec<&str> = targets(found)
        .filter_map(|target| systems::folders(&target.folders))
        .flat_map(|folders| folders.for_folder(folder))
        .map(|system| system.id)
        .collect();
    consoles.sort_unstable();
    consoles.dedup();
    match consoles.as_slice() {
        [] => systems::find(folder).map(|system| system.id.to_string()),
        [console] => Some(console.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod openemu_lutris;
#[cfg(test)]
mod tests {
    use crate::detect::detect;

    #[test]
    fn a_home_folder_and_its_well_known_folders_are_personal() {
        let home = std::env::home_dir().unwrap();
        for folder in [&*home, home.parent().unwrap(), &home.join("Downloads")] {
            assert!(super::is_personal(folder), "{}", folder.display());
        }
        let dir = tempfile::tempdir().unwrap();
        let folder = |path: &str| {
            std::fs::create_dir_all(dir.path().join(path)).unwrap();
            dir.path().join(path)
        };
        // A home folder that was copied here, and a folder that only has such a name.
        folder("copy/Desktop");
        assert!(super::is_personal(&folder("copy")));
        assert!(super::is_personal(&folder("downloads")));
        // A game can have music of its own, and lie in `Downloads`.
        folder("downloads/Digger/Music");
        assert!(!super::is_personal(&folder("downloads/Digger")));
    }

    #[test]
    fn the_folder_of_retroarch_is_named_for_products_that_bring_it() {
        let named = |files: &[&str]| {
            let dir = tempfile::tempdir().unwrap();
            files.iter().for_each(|file| fixtures::write(dir.path(), file, b"x"));
            let settings = super::read(&detect(dir.path()).remove(0)).unwrap().settings;
            let folders = settings.iter().filter(|hint| hint.emulator == "retroarch");
            let path = |path: &std::path::Path| path.strip_prefix(dir.path()).unwrap().to_owned();
            folders.map(|hint| path(&hint.path)).collect::<Vec<_>>()
        };
        let onion = [".tmp_update/onionVersion/version.txt", "Roms/GB/Orbit.gb"];
        assert!(named(&onion).is_empty(), "it isn't there");
        let with_retroarch = [&onion[..], &["RetroArch/.retroarch/config/mGBA/Orbit.cfg"]].concat();
        assert_eq!(named(&with_retroarch), [std::path::Path::new("RetroArch/.retroarch")]);
        let batocera = [
            "system/batocera.conf",
            "roms/gb/Orbit.gb",
            "system/configs/retroarch/config/Gambatte/Orbit.cfg",
        ];
        assert_eq!(named(&batocera), [std::path::Path::new("system/configs/retroarch")]);
    }
}
