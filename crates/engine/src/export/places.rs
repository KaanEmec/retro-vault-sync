//! Which folder each file of an export really goes to.
//!
//! A planned path is always the target's usual one, such as `ES-DE/gamelists/psx/gamelist.xml`.
//! The person can give the games, the pictures or the lists a folder of their own, perhaps on
//! another drive. [`Places`] is the only one that knows about it, so every path of an export is
//! resolved here.

use super::manifest::FOLDER;
use super::place::Part;
use super::{Reason, Request};
use crate::drive::{self, Identity, Space, check_apart, drive_of, usual_block};
use crate::file_names::FileSystem;
use crate::{Error, Result};
use formats::paths::parent;
use formats::rules::Target;
use formats::systems;
use std::path::{Path, PathBuf};

/// The parts that can have a folder of their own.
const PARTS: [Part; 3] = [Part::Games, Part::Pictures, Part::Lists];

#[derive(Debug, Clone)]
pub struct Places {
    /// The export root, and then what lies apart from it.
    all: Vec<Place>,
    /// Folders of other parts that the launcher's settings put below the usual folder of a part
    /// that lies apart, such as `retrodeck/roms/media`. They don't go along with it.
    stay: Vec<String>,
}

#[derive(Debug, Clone)]
struct Place {
    /// `None` for the export root.
    part: Option<Part>,
    /// The folder below the root that it stands for.
    usual: String,
    folder: PathBuf,
}

/// The drive of one place, as the plan found it.
#[derive(Debug, Clone)]
pub struct OnDrive {
    pub identity: Identity,
    /// As the operating system names it.
    pub file_system: String,
    pub space: Space,
}

impl OnDrive {
    pub(super) fn of(folder: &Path) -> Result<OnDrive> {
        let drive = drive_of(folder)?;
        let unknown = Space { total: 0, free: u64::MAX, block: usual_block(&drive.file_system, 0) };
        Ok(OnDrive {
            identity: drive::identity(folder)?,
            space: drive.space.unwrap_or(unknown),
            file_system: drive.file_system,
        })
    }
}

/// The target's usual folder for a part that can also lie elsewhere, or `None` when it can't.
/// `target` is the one of the rule file.
pub fn usual_folder(target: &Target, part: Part) -> Option<&str> {
    // On these devices the settings of each console name the folders, relative to the card.
    if target.options.contains_key("console-config") {
        return None;
    }
    let games = above(&target.roms.path);
    let pictures = || {
        let mut folders = target.media.iter().map(|slot| above(&slot.path));
        let first = folders.next()?;
        folders.all(|folder| folder == first).then_some(first)
    };
    let lists = || target.lists.first().map(|list| above(list));
    let folder = match part {
        // Only a launcher with a setting for it finds the games in any folder.
        Part::Games => {
            return Some(games).filter(|games| target.moved_by.values().any(|m| m == games));
        }
        // In one folder with each other, neither can go without the other.
        Part::Pictures | Part::Lists if pictures() == lists() => return None,
        Part::Pictures => pictures()?,
        Part::Lists => lists()?,
        Part::SystemFiles => return None,
    };
    let is_apart = !folder.is_empty() && !is_in(folder, games) && !is_in(games, folder);
    is_apart.then_some(folder)
}

/// The folder above everything that has a name of its own for each console or game.
pub(super) fn above(template: &str) -> &str {
    let fixed = template.split('{').next().unwrap_or_default();
    fixed.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// Whether a logical path is this folder or lies below it.
fn is_in(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The parts of this target that can have a folder of their own.
pub fn parts(target: &Target) -> impl Iterator<Item = Part> {
    PARTS.into_iter().filter(|part| usual_folder(target, *part).is_some())
}

impl Places {
    /// `target` is the one of the rule file.
    pub fn new(request: &Request, target: &Target) -> Result<Places> {
        let mut all =
            vec![Place { part: None, usual: String::new(), folder: request.root.clone() }];
        for (part, folder) in &request.folders {
            let usual = usual_folder(target, *part).ok_or_else(|| {
                let name = &target.name;
                Error::Refused(format!("{name} can't have its {} in another folder", part.noun()))
            })?;
            if !folder.is_absolute() {
                return Err(Error::Invalid(format!("{} is no whole path", folder.display())));
            }
            all.push(Place { part: Some(*part), usual: usual.into(), folder: folder.clone() });
        }
        Ok(Places { all, stay: Vec::new() })
    }

    /// Finds the folders that stay at the export root. `target` has those that the settings name.
    pub(super) fn follow(&mut self, target: &Target) {
        let parts = [
            (Part::Games, Some(above(&target.roms.path))),
            (Part::Pictures, target.media.first().map(|slot| above(&slot.path))),
            (Part::Lists, target.lists.first().map(|list| above(list))),
            (Part::SystemFiles, target.bios.as_deref()),
        ];
        let is_at_root = |part| self.apart().all(|(apart, _)| apart != part);
        let folders =
            parts.into_iter().filter_map(|(part, folder)| folder.filter(|_| is_at_root(part)));
        let below = |folder: &&str| self.usual().any(|usual| is_in(folder, usual));
        self.stay = folders.filter(below).map(String::from).collect();
    }

    /// The export root first.
    pub fn folders(&self) -> impl Iterator<Item = &Path> {
        self.all.iter().map(|place| place.folder.as_path())
    }

    /// What lies apart from the export root.
    pub fn apart(&self) -> impl Iterator<Item = (Part, &Path)> {
        self.all.iter().filter_map(|place| Some((place.part?, place.folder.as_path())))
    }

    /// The usual folders of what lies apart.
    pub(super) fn usual(&self) -> impl Iterator<Item = &str> {
        self.all[1..].iter().map(|place| place.usual.as_str())
    }

    pub fn root(&self) -> &Path {
        &self.all[0].folder
    }

    /// Position among [`Places::folders`], and the path below that folder.
    pub fn split<'p>(&self, path: &'p str) -> (usize, &'p str) {
        let stays = |usual: &str| {
            self.stay.iter().any(|folder| is_in(folder, usual) && is_in(path, folder))
        };
        let apart = self.all.iter().enumerate().skip(1);
        let found = apart.filter(|(_, place)| is_in(path, &place.usual) && !stays(&place.usual));
        match found.max_by_key(|(_, place)| place.usual.len()) {
            Some((at, place)) => (at, path[place.usual.len()..].trim_start_matches('/')),
            None => (0, path),
        }
    }

    /// The path in the plan of one below the folder at this position.
    pub(super) fn path_of(&self, at: usize, below: &str) -> String {
        match self.all[at].usual.as_str() {
            "" => below.into(),
            usual => format!("{usual}/{below}"),
        }
    }

    /// The real folder that a path belongs to, and the path below it.
    pub(super) fn of<'p>(&self, path: &'p str) -> (&Path, &'p str) {
        let (at, below) = self.split(path);
        (&self.all[at].folder, below)
    }

    /// Only to look at. A link on the way can lead out of the place.
    pub(super) fn join(&self, path: &str) -> PathBuf {
        match self.of(path) {
            (folder, "") => folder.to_path_buf(),
            (folder, below) => folder.join(below),
        }
    }

    /// Where to write. Fails when a link leads out of the folder that the path belongs to. Call
    /// it again right before writing.
    pub fn within(&self, path: &str) -> Result<PathBuf> {
        match self.of(path) {
            (folder, "") => Ok(folder.to_path_buf()),
            (folder, below) => drive::within(folder, below),
        }
    }

    /// Where a link on the way to this path leads, when that is outside the folder it belongs to.
    pub(super) fn link_out(&self, path: &str) -> Option<PathBuf> {
        let (folder, below) = self.of(path);
        if below.is_empty() { None } else { drive::link_out(folder, below) }
    }

    /// Whether an error is about one file, because every place still answers.
    pub(super) fn is_one_file(&self, error: &Error) -> bool {
        self.folders().all(|folder| drive::is_one_file(error, folder))
    }

    /// What the person is shown: the path below the export root, or the whole path of a file that
    /// lies apart from it.
    pub fn shown(&self, path: &str) -> String {
        match self.split(path).0 {
            0 => path.into(),
            // Written with one kind of slash on Windows, too.
            _ => self.join(path).components().collect::<PathBuf>().display().to_string(),
        }
    }

    /// A file that has the name of this folder, or of one above it. As the person is shown it.
    pub(super) fn file_instead(&self, folder: &str) -> Option<String> {
        let start = folder.len() - self.split(folder).1.len();
        let ends = folder.match_indices('/').map(|(end, _)| end).chain([folder.len()]);
        let mut above = ends.filter(|end| *end > start).map(|end| &folder[..end]);
        above.find(|above| self.join(above).is_file()).map(|above| self.shown(above))
    }

    /// What the app can't replace: a file where a folder is needed, or the other way round.
    pub(super) fn in_the_way(&self, path: &str) -> Option<Reason> {
        match self.file_instead(parent(path)) {
            Some(name) => Some(Reason::FileThere { name }),
            None => self.join(path).is_dir().then_some(Reason::FolderThere),
        }
    }

    /// Whether this place holds or lies in another part of the export, or in the app's own folder.
    /// Then two files could meet under one name. `target` has the folders that are in use.
    pub(super) fn overlaps(&self, at: usize, target: &Target) -> Result<bool> {
        let Place { usual, folder, .. } = &self.all[at];
        if at == 0 {
            return Ok(false);
        }
        let real = drive::resolved(folder)?;
        if real.components().any(|part| part.as_os_str() == FOLDER) {
            return Ok(true);
        }
        // A folder that stays, but could be the one of a console.
        let consoles = systems::folders(&target.folders);
        let is_console = |name: &str| consoles.is_some_and(|set| !set.for_folder(name).is_empty());
        let mut below = self.stay.iter().filter(|folder| is_in(folder, usual));
        if below.any(|stays| stays[usual.len()..].split('/').nth(1).is_none_or(is_console)) {
            return Ok(true);
        }
        let others = folders_in_use(target).into_iter().filter(|other| self.split(other).0 != at);
        let others: Vec<PathBuf> = others.map(|other| self.join(other)).collect();
        match check_apart(folder, &others) {
            Err(Error::Refused(_)) => Ok(true),
            other => other.map(|()| false),
        }
    }
}

/// Every folder that an export to this target can write to.
pub(super) fn folders_in_use(target: &Target) -> Vec<&str> {
    let options = target.options.values().filter(|value| value.contains('{'));
    let paths = [&target.lists, &target.create, &target.delete, &target.pending_edits];
    let mut folders: Vec<&str> = std::iter::once(&target.roms.path)
        .chain(paths.into_iter().flatten())
        .chain(target.media.iter().map(|slot| &slot.path))
        .chain(options)
        .map(|path| above(path))
        .chain(target.bios.as_deref())
        .filter(|folder| !folder.is_empty())
        .collect();
    folders.sort_unstable();
    folders.dedup();
    folders
}

/// Names that every place accepts. A picture is named after its game, so both need one name.
pub(super) fn common_rules(rules: &[Vec<FileSystem>]) -> Vec<FileSystem> {
    let mut common: Vec<FileSystem> = Vec::new();
    for rule in rules.iter().flatten() {
        if !common.contains(rule) {
            common.push(*rule);
        }
    }
    common
}

#[cfg(test)]
mod tests {
    use super::*;
    use formats::rules;

    #[test]
    fn a_launcher_offers_the_folders_that_it_keeps_apart_from_its_games() {
        let of = |id: &str| -> Vec<Part> { parts(rules::get(id).unwrap()).collect() };
        let (all, both) = (PARTS.to_vec(), vec![Part::Pictures, Part::Lists]);
        for id in ["es-de-linux", "es-de-macos", "es-de-windows", "retrodeck", "emudeck"] {
            assert_eq!(of(id), all, "{id}");
        }
        assert_eq!(of("emudeck-windows"), all);
        for id in ["es-de-android", "retroarch-linux", "retroarch-android", "lakka", "ludo"] {
            assert_eq!(of(id), both, "{id}");
        }
        assert_eq!((of("muos"), of("folders")), (vec![Part::Pictures], vec![Part::Pictures]));
        // Trimui's own settings say where the pictures are, relative to the card.
        for id in ["onion", "batocera", "knulli", "retropie", "minui", "trimui", "crossmix"] {
            assert_eq!(of(id), [], "{id}");
        }
        assert_eq!(of("daijisho"), [], "its pictures and lists are in one folder");
    }

    /// A whole path on this system.
    fn whole(path: &str) -> PathBuf {
        let drive = if cfg!(windows) { "C:" } else { "" };
        format!("{drive}{path}").into()
    }

    #[test]
    fn a_path_belongs_to_the_folder_that_stands_for_its_usual_one() {
        let target = rules::get("es-de-linux").unwrap();
        let folders = [(Part::Lists, whole("/lists")), (Part::Pictures, whole("/pictures"))];
        let request =
            Request { root: whole("/card"), folders: folders.into(), ..Request::default() };
        let places = Places::new(&request, target).unwrap();
        for (path, place) in [
            ("ROMs/gba/Orbit.gba", "/card/ROMs/gba/Orbit.gba"),
            ("ES-DE/gamelists/gba/gamelist.xml", "/lists/gba/gamelist.xml"),
            ("ES-DE/gamelists", "/lists"),
            ("ES-DE/gamelists-old/a.xml", "/card/ES-DE/gamelists-old/a.xml"),
            ("ES-DE/downloaded_media/gba/covers/Orbit.png", "/pictures/gba/covers/Orbit.png"),
        ] {
            assert_eq!(places.join(path), whole(place), "{path}");
        }
        assert_eq!(places.shown("ROMs/gba/Orbit.gba"), "ROMs/gba/Orbit.gba");
    }

    #[test]
    fn system_files_below_the_old_folder_of_the_games_stay_there() {
        let target = rules::get("retrodeck").unwrap();
        let folders = [(Part::Games, whole("/card"))].into();
        let request = Request { root: whole("/home"), folders, ..Request::default() };
        let mut places = Places::new(&request, target).unwrap();
        let bios = "retrodeck/roms/bios";
        places.follow(&target.with_folders(&[("retrodeck/bios", Some(bios.into()))]));
        for (path, place) in [
            ("retrodeck/roms/bios/boot.bin", "/home/retrodeck/roms/bios/boot.bin"),
            ("retrodeck/roms/gba/Orbit.gba", "/card/gba/Orbit.gba"),
            ("retrodeck/roms/bios-hacks/a.bin", "/card/bios-hacks/a.bin"),
        ] {
            assert_eq!(places.join(path), whole(place), "{path}");
        }
    }

    #[test]
    fn a_part_that_the_launcher_looks_for_beside_the_games_gets_no_other_folder() {
        let folders = [(Part::Pictures, "/pictures".into())].into();
        let request = Request { root: "/card".into(), folders, ..Request::default() };
        let refused = Places::new(&request, rules::get("onion").unwrap()).unwrap_err();
        assert_eq!(refused.to_string(), "Onion can't have its pictures in another folder");
    }
}
