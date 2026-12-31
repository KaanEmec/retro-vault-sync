//! Where this destination keeps each console. Launchers rename their folders, let settings
//! move them, and link them to other drives.

use super::gather::Draft;
use super::layout::split_type;
use super::lists;
use super::place::{Notice, Part};
use super::places::Places;
use super::{Blocker, Plan, PlannedFile, Reason, What};
use crate::drive::{resolved, within};
use crate::file_names::{self, FileSystem, Planned, key};
use formats::minui::folder_tag;
use formats::model::{ExportGame, Field, Moved};
use formats::paths::file_name;
use formats::read::es_de::{folder_settings, taken_by_name};
use formats::read::handheld::{console_folders, lacks_console};
use formats::read::server_layout;
use formats::rules::{Target, Writer};
use formats::systems::{self, Folder};
use formats::write;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// The target with the folders that the launcher's own settings name. EmuDeck and RetroDECK can
/// move each of them, and a server the one with the games. The export leaves out what is kept
/// outside the export root and says so, unless the person chose a folder for it.
pub(super) fn follow(
    export: &mut Places,
    target: &'static Target,
    notices: &mut Vec<Notice>,
    blockers: &mut Vec<Blocker>,
) -> Cow<'static, Target> {
    let root = export.root();
    if target.roms.or_in_root
        && let Some(above) = target.roms.path.strip_suffix("/{folder}")
        && !root.join(above).exists()
        && systems::folders(&target.folders)
            .is_some_and(|set| folders_in(root).iter().any(|name| !set.for_folder(name).is_empty()))
    {
        return Cow::Owned(target.with_folders(&[(above, Some(String::new()))]));
    }
    if let Some(layout) = server_layout(root, &target.product) {
        let usual = target.roms.path.trim_end_matches("/{folder}");
        return match layout {
            Ok(layout) if layout.games != usual => {
                Cow::Owned(target.with_folders(&[(usual, Some(layout.games))]))
            }
            Ok(_) => Cow::Borrowed(target),
            Err(why) => {
                let text = format!("The export can't start yet. {why}");
                blockers.push(Blocker::OtherFolder { text });
                Cow::Borrowed(target)
            }
        };
    }
    let mut places = Vec::new();
    // `None` where nothing here says which place it is.
    let mut outside: HashMap<&str, Option<PathBuf>> = HashMap::new();
    for (name, place) in folder_settings(root, &target.product) {
        let Some(usual) = target.moved_by.get(&name) else { continue };
        let real = below(root, &place);
        if real.is_none() {
            outside.insert(usual, Some(place));
        }
        places.push((usual.as_str(), real));
    }
    // A memory card has no settings.
    let games = target.roms.path.trim_end_matches("/{folder}");
    if places.is_empty() && root.join(games).is_dir() {
        for usual in &target.kept_at_home {
            if root.join(usual).symlink_metadata().is_err() {
                outside.insert(usual, None);
                places.push((usual.as_str(), None));
            }
        }
    }
    if let Some((settings, folder)) = taken_by_name(root, &target.product)
        && !export.usual().any(|chosen| chosen == games)
    {
        notices.push(Notice::TakenByName { settings, folder: folder.display().to_string() });
    }
    // The person's own choice comes first. `Places` leads from the usual folder to it.
    for chosen in export.usual() {
        outside.remove(chosen);
        places.retain(|(usual, _)| *usual != chosen);
        places.push((chosen, Some(chosen.into())));
    }
    if places.iter().all(|(usual, real)| real.as_deref() == Some(*usual)) {
        return Cow::Borrowed(target);
    }
    let kept_outside = |path: &str| {
        let above = places.iter().filter(|(usual, _)| Path::new(path).starts_with(usual));
        let (usual, _) = above.max_by_key(|(usual, _)| usual.len())?;
        Some((*usual, outside.get(usual)?.as_deref()))
    };
    let parts = [
        (Part::Lists, target.lists.first()),
        (Part::Pictures, target.media.first().map(|slot| &slot.path)),
        (Part::SystemFiles, target.bios.as_ref()),
    ];
    let parts = parts.map(|(what, path)| (what, path.map(|path| kept_outside(path))));
    if let Some((usual, Some(place))) = kept_outside(&target.roms.path) {
        let library = library_of(place, usual);
        let is_there = |place: Option<&Path>| {
            library.as_ref().zip(place).is_some_and(|(library, place)| place.starts_with(library))
        };
        let stay = parts.iter().filter_map(|(what, place)| {
            let place = (*place)?.and_then(|(_, place)| place);
            (!is_there(place)).then_some(*what)
        });
        let stay: Vec<Part> = stay.collect();
        blockers.push(games_elsewhere(target, place, library.as_deref(), &stay));
    }
    for (what, place) in parts {
        let Some(Some((_, place))) = place else { continue };
        let place = place.map_or(HOME.into(), |place| place.display().to_string());
        notices.push(Notice::Elsewhere { what, folders: Vec::new(), place, choose: None });
    }
    let target = target.with_folders(&places);
    export.follow(&target);
    Cow::Owned(target)
}

const HOME: &str = "another place, usually the home folder of the device";

/// `library` is the folder to choose instead, and `stay` what an export to it doesn't reach.
fn games_elsewhere(
    target: &Target,
    place: &Path,
    library: Option<&Path>,
    stay: &[Part],
) -> Blocker {
    let (name, place) = (&target.name, place.display());
    let mut text = format!("{name} keeps its games in {place}, outside the chosen folder.");
    text += &match library {
        Some(folder) => format!(" Choose {} instead.", folder.display()),
        None => " This export wouldn't reach them.".into(),
    };
    let lost = [(Part::Lists, "titles"), (Part::Pictures, "pictures")];
    let lost = lost.iter().filter(|(part, _)| library.is_some() && stay.contains(part));
    let lost: Vec<&str> = lost.map(|(_, name)| *name).collect();
    if !lost.is_empty() {
        text += &format!(
            " New games get no {} there, because {name} keeps those in another place.",
            lost.join(" and no ")
        );
    }
    Blocker::OtherFolder { text }
}

/// The path relative to `root`, when it is inside.
fn below(root: &Path, place: &Path) -> Option<String> {
    let inside = match place.strip_prefix(root) {
        Ok(inside) => inside.to_path_buf(),
        Err(_) => resolved(place).ok()?.strip_prefix(resolved(root).ok()?).ok()?.to_path_buf(),
    };
    let inside = inside.to_str()?.replace('\\', "/");
    within(root, &inside).ok().map(|_| inside)
}

/// The export root that has `usual`, or a folder above it, at `place`.
fn library_of(place: &Path, usual: &str) -> Option<PathBuf> {
    let part = Path::new(usual).ancestors().find(|part| place.ends_with(part))?;
    let depth = part.components().count();
    place.ancestors().nth(depth).filter(|_| depth > 0).map(Path::to_path_buf)
}

/// What the card's own settings say about a console.
#[derive(Debug, Clone, Default, PartialEq)]
struct Settings {
    moved: Moved,
    no_titles: bool,
    own_pictures: bool,
    /// Media slots with a folder outside the chosen one, and that folder.
    outside: Vec<(String, String)>,
}

/// Where the card's settings look for the games and pictures of a console. `listed` is any game
/// of it, and `rules` are the names that the card can hold.
fn settings(
    root: &Path,
    target: &Target,
    listed: &ExportGame,
    rules: &[FileSystem],
    notices: &mut Vec<Notice>,
) -> Settings {
    let folder = listed.folder.clone();
    let settings = match console_folders(root, target, &folder) {
        None => return Settings::default(),
        Some(Ok(settings)) => settings,
        Some(Err(problem)) => {
            notices.push(Notice::ConsoleSettings { folder, problem });
            return Settings::default();
        }
    };
    let (mut slots, mut outside) = (Vec::new(), Vec::new());
    for (slot, place) in settings.slots {
        match place {
            Ok(folder) => slots.push((slot, folder)),
            Err(place) => outside.push((slot, place)),
        }
    }
    let paths = [Some(&settings.games), settings.pictures.as_ref()].into_iter().flatten();
    let paths = paths.chain(slots.iter().map(|(_, folder)| folder));
    let planned: Vec<_> = paths.map(|path| Planned { path: path.clone(), locked: true }).collect();
    if let Some(index) = file_names::plan(&planned, rules).refused.first() {
        let problem = format!("the card can't have a folder {}", planned[*index].path);
        notices.push(Notice::ConsoleSettings { folder, problem });
        return Settings::default();
    }
    let no_titles = !target.lists.is_empty() && settings.list.is_none();
    let moved = Moved { games: Some(settings.games), pictures: settings.pictures, slots };
    let game = ExportGame { moved: moved.clone(), ..listed.clone() };
    let lists: Vec<_> = target.lists.iter().map(|list| write::place(target, list, &game)).collect();
    let is_ours = |list: &String| lists.iter().any(|ours| ours.eq_ignore_ascii_case(list));
    if let Some(list) = settings.list.filter(|list| !lists.is_empty() && !is_ours(list)) {
        notices.push(Notice::MovedList { folder, list });
    }
    Settings { moved, no_titles, own_pictures: settings.own_pictures, outside }
}

/// One console folder of the plan.
struct Console {
    folder: String,
    settings: Settings,
    excluded: Option<Reason>,
}

/// Gives each game the folder that its console really has. What a console shows neither titles
/// nor pictures of is said once.
pub(super) fn settle(
    drafts: &mut [Draft],
    places: &Places,
    target: &Target,
    version: Option<&str>,
    rules: &[FileSystem],
    notices: &mut Vec<Notice>,
) {
    let root = places.root();
    // The launcher shows the console of a list, wherever its games and pictures are.
    let others = target.lists.iter().chain(target.media.iter().map(|slot| &slot.path));
    let above: BTreeSet<&str> =
        others.filter(|_| target.own_names).filter_map(|path| above_console(path)).collect();
    let above = above.into_iter().chain(above_console(&target.roms.path));
    let there: Vec<_> = above.map(|above| folders_in(&places.join(above))).collect();
    let server = server_layout(root, &target.product).and_then(Result::ok);
    let mut known: HashMap<String, Console> = HashMap::new();
    let mut links: HashMap<String, Option<PathBuf>> = HashMap::new();
    let (mut no_titles, mut own_pictures) = (BTreeSet::new(), BTreeSet::new());
    let mut outside: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut drafts: Vec<(&'static Folder, &mut Draft)> = drafts
        .iter_mut()
        .filter(|draft| draft.game.excluded.is_none())
        .filter_map(|draft| Some((draft.folder?, draft)))
        .collect();
    for (usual, draft) in &mut drafts {
        draft.game.listed.folder = usual.name_in(version.unwrap_or_default()).into();
    }
    let listed: Vec<&ExportGame> = drafts.iter().map(|(_, draft)| &draft.game.listed).collect();
    let mut settled = lists::settle_folders(target, places, &listed).map(Vec::into_iter);
    for (usual, draft) in drafts {
        let own = settled.as_mut().and_then(Iterator::next);
        let listed = &mut draft.game.listed;
        let name = own.as_ref().map_or(usual.name, |own| &own.folder).to_string();
        let console = known.entry(name).or_insert_with_key(|name| {
            let there = match (&own, &server) {
                (Some(_), _) => Some(name.clone()),
                (None, Some(server)) => {
                    server.console_folder(usual, there.first().map_or(&[], Vec::as_slice))
                }
                (None, None) => there
                    .iter()
                    .find_map(|there| name_there(target, usual, there, rules))
                    .map(String::from),
            };
            if let Some(there) = there {
                listed.folder = there;
            }
            let hidden = server.as_ref().and_then(|server| server.hides(&listed.folder));
            let not_set_up = lacks_console(root, target, &listed.folder);
            Console {
                settings: settings(root, target, listed, rules, notices),
                folder: listed.folder.clone(),
                excluded: match hidden {
                    Some(why) => Some(Reason::Hidden { why }),
                    None => not_set_up.then_some(Reason::NotSetUp),
                },
            }
        });
        listed.folder.clone_from(&console.folder);
        listed.moved = console.settings.moved.clone();
        if let Some(own) = own {
            // A BIOS set has to lie beside the games that need it.
            draft.starts_elsewhere = own.is_elsewhere && !draft.game.needed;
            listed.moved.games = own.games.or(listed.moved.games.take());
        }
        draft.game.folder = Some(console.folder.clone());
        draft.game.excluded.clone_from(&console.excluded);
        let games = write::place(target, &target.roms.path, listed);
        let folder = match listed.entry.rsplit_once('/') {
            Some((folder, _)) => format!("{games}/{folder}"),
            None => games,
        };
        let link = links.entry(folder).or_insert_with_key(|folder| places.link_out(folder));
        if let Some(place) = link {
            let place = place.display().to_string();
            draft.game.excluded = Some(Reason::Elsewhere { place });
        }
        if draft.game.excluded.is_some() {
            continue;
        }
        let title = listed.fields.get(&Field::Title).filter(|title| !title.is_empty());
        if console.settings.no_titles
            && title.is_some_and(|title| title != split_type(file_name(&listed.entry)).0)
        {
            no_titles.insert(console.folder.clone());
        }
        if console.settings.own_pictures && !draft.choices.is_empty() {
            draft.choices.clear();
            own_pictures.insert(console.folder.clone());
        }
        draft.choices.retain(|choice| {
            let slot = &target.media[choice.slot].name;
            let place = console.settings.outside.iter().find(|(name, _)| name == slot);
            if let Some((_, place)) = place {
                let folders = outside.entry(place.clone()).or_default();
                folders.insert(console.folder.clone());
            }
            place.is_none()
        });
    }
    notices.extend(no_titles.into_iter().map(|folder| Notice::NoTitles { folder }));
    notices.extend(own_pictures.into_iter().map(|folder| Notice::OwnPictures { folder }));
    notices.extend(outside.into_iter().map(|(place, folders)| Notice::Elsewhere {
        what: Part::Pictures,
        folders: folders.into_iter().collect(),
        place,
        choose: None,
    }));
}

/// The folder that holds the folders of the consoles.
fn above_console(path: &str) -> Option<&str> {
    path.split_once("{folder}").map(|(above, _)| above).filter(|above| above.ends_with('/'))
}

/// Names of the folders directly in this one.
fn folders_in(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.path().is_dir());
    let mut names: Vec<_> =
        folders.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// The console's folder that is there, perhaps under another name that the launcher takes too.
/// A second one would split the console, or belong to a newer version.
fn name_there<'a>(
    target: &Target,
    folder: &Folder,
    there: &'a [String],
    rules: &[FileSystem],
) -> Option<&'a str> {
    let find = |name: &str| there.iter().find(|there| key(there, rules) == key(name, rules));
    if find(folder.name).is_some() {
        return Some(folder.name);
    }
    let same_tag = |there: &&String| {
        let tag = folder_tag(there).1;
        tag.eq_ignore_ascii_case(folder_tag(folder.name).1)
    };
    // A launcher with bare tags reads no folder with a name before it.
    let has_name = target.writer == Writer::Minui && folder.name.ends_with(')');
    let tagged = || there.iter().find(same_tag).filter(|_| has_name);
    folder.former_names().find_map(find).or_else(tagged).map(String::as_str)
}

/// What the plan leaves out because a link at the destination leads out of the chosen folder.
pub(super) fn elsewhere(plan: &Plan) -> Vec<Notice> {
    let mut found: BTreeMap<(Part, &str), BTreeSet<&str>> = BTreeMap::new();
    let mut consoles: BTreeMap<&str, &ExportGame> = BTreeMap::new();
    for game in &plan.games {
        consoles.entry(&game.listed.folder).or_insert(&game.listed);
        if let Some(Reason::Elsewhere { place }) = &game.excluded {
            found.entry((Part::Games, place)).or_default().insert(&game.listed.folder);
        }
    }
    let of_list = |file: &PlannedFile| {
        let is_it = |game: &ExportGame| {
            plan.target.lists.iter().any(|list| write::place(&plan.target, list, game) == file.path)
        };
        consoles.iter().find(|(_, game)| is_it(game)).map(|(folder, _)| *folder)
    };
    for file in &plan.files {
        let Some(Reason::Elsewhere { place }) = &file.reason else { continue };
        let (part, folder) = match file.what {
            What::Media(_) => {
                (Part::Pictures, file.game.map(|at| plan.games[at].listed.folder.as_str()))
            }
            What::List => (Part::Lists, of_list(file)),
            What::GameList => (Part::Lists, None),
            What::Game => (Part::Games, None),
            What::SystemFile | What::Marker => (Part::SystemFiles, None),
        };
        found.entry((part, place)).or_default().extend(folder);
    }
    let notice = |((what, place), folders): ((Part, &str), BTreeSet<&str>)| {
        let first = folders.first().and_then(|folder| consoles.get(folder));
        let choose = match (what, first) {
            (Part::Games, Some(game)) => {
                let usual = write::place(&plan.target, &plan.target.roms.path, game);
                library_of(Path::new(place), &usual)
            }
            (Part::Lists, _) => folder_with_both(plan, Path::new(place)),
            _ => None,
        };
        Notice::Elsewhere {
            what,
            folders: folders.into_iter().map(String::from).collect(),
            place: place.into(),
            choose: choose.map(|folder| folder.display().to_string()),
        }
    };
    found.into_iter().map(notice).collect()
}

/// The folder above `lists` whose launcher settings lead to the games at the export root. An
/// export to it reaches both.
fn folder_with_both(plan: &Plan, lists: &Path) -> Option<PathBuf> {
    let target = &plan.target;
    let usual = target.roms.path.strip_suffix("/{folder}")?;
    let games = resolved(&plan.places.join(usual)).ok()?;
    let holds_games = |folder: &&Path| {
        let mut settings = folder_settings(folder, &target.product).into_iter();
        games.starts_with(folder)
            && settings.any(|(name, place)| {
                target.moved_by.get(&name).is_some_and(|moved| moved == usual)
                    && resolved(&place).is_ok_and(|place| place == games)
            })
    };
    lists.ancestors().find(holds_games).map(Path::to_path_buf)
}

#[cfg(test)]
mod tests;
