//! Where the files of one game go inside its console folder.

use crate::catalog::releases::{Part, Release, Role};
use crate::file_names::composed;
use crate::identify::types::type_of;
use formats::arcade;
use formats::descriptors::{self, Kind};
use formats::names;
use formats::names::title_key;
use formats::paths::{file_name, join, parent, resolve};
use formats::rules::{DiscLayout, Target};
use formats::write;
use std::collections::BTreeSet;

/// Names that say nothing about the game. Two such games in one folder would be one file.
const GENERIC: [&str; 4] = ["disc", "disk", "game", "image"];

#[derive(Debug, Default, PartialEq)]
pub(super) struct Placed {
    /// What is launched, relative to the console folder.
    pub entry: String,
    /// Position in `Release::parts` and the new path, relative to the console folder.
    pub files: Vec<(usize, String)>,
    /// A playlist for discs that have none: its path and the parts it lists.
    pub playlist: Option<(String, Vec<usize>)>,
    /// Discs without a playlist, which the person picks from the list.
    pub single_discs: Vec<String>,
    /// The files find each other by name.
    pub locked: bool,
    /// Name of the launched file before it got the number it has in the vault.
    pub renamed_from: Option<String>,
}

impl Placed {
    /// What starts a game that is a whole folder, as in [`ExportGame::starts`].
    pub fn starts(&self) -> Option<String> {
        let files = || self.files.iter().map(|(_, path)| path.as_str());
        let is_folder = self.playlist.is_none() && files().all(|path| path != self.entry);
        is_folder.then(|| write::start_of(&self.entry, files()).unwrap_or_default().to_string())
    }

    /// Puts all files into a folder below the console folder.
    pub fn move_into(&mut self, folder: &str) {
        let files = self.files.iter_mut().map(|(_, path)| path);
        let playlist = self.playlist.iter_mut().map(|(path, _)| path);
        for path in files.chain(playlist).chain(&mut self.single_discs).chain([&mut self.entry]) {
            *path = join(folder, path);
        }
    }

    /// Gives a game of one file another file name.
    pub fn rename(&mut self, new: &str) {
        let [(_, path)] = &mut self.files[..] else { return };
        if new != path {
            self.renamed_from.get_or_insert_with(|| path.clone());
            self.entry = new.into();
            *path = new.into();
        }
    }
}

/// The folders that the game had below its console folder, for a target that looks into them.
/// The game's own folder isn't one of them, because every target has its own rule for that.
pub(super) fn subfolder(target: &Target, release: &Release, had: &str) -> String {
    // Parents, BIOS and device sets are found beside each other.
    if !target.roms.subfolders || arcade::has_sets(&release.system) {
        return String::new();
    }
    let mut folders: Vec<&str> = had.split('/').filter(|name| !name.is_empty()).collect();
    if folders.iter().any(|name| name.starts_with('.')) {
        return String::new();
    }
    let lead = release.parts.iter().find(|part| part.is_entry).or(release.parts.first());
    let title = |name: &str| title_key(&names::parse(name, false).title);
    let is_own = |folder: &str| {
        lead.is_some_and(|lead| title(&format!("{folder}.m3u")) == title(file_name(&lead.name)))
    };
    if folders.last().is_some_and(|folder| is_own(folder)) {
        folders.pop();
    }
    folders.join("/")
}

/// The part of `folder` that the target still looks into, when the game itself needs folders.
pub(super) fn reachable<'a>(target: &Target, folder: &'a str, entry: &str) -> &'a str {
    let Some(most) = target.roms.max_depth else { return folder };
    let left = (most as usize).saturating_sub(entry.matches('/').count());
    let end = folder.match_indices('/').map(|(at, _)| at).chain([folder.len()]);
    end.take(left).last().map_or("", |end| &folder[..end])
}

/// Like [`split_type`], but the picture cartridges of PICO-8 keep both parts of their type.
pub(super) fn split_whole_type(name: &str) -> (&str, &str) {
    match type_of(name).as_str() {
        "p8.png" => name.split_at(name.len() - ".p8.png".len()),
        _ => split_type(name),
    }
}

pub(super) fn split_type(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    }
}

/// Whether a part goes to the destination. Updates and add-ons would be listed as games.
pub(super) fn is_exported(part: &Part) -> bool {
    !matches!(part.role, Role::Update | Role::Addon)
}

/// `with_playlists`: the target shows `.m3u` files of this console.
pub(super) fn place(release: &Release, discs: DiscLayout, with_playlists: bool) -> Placed {
    let parts: Vec<(usize, &Part)> =
        release.parts.iter().enumerate().filter(|(_, part)| is_exported(part)).collect();
    let lead = parts.iter().find(|(_, part)| part.is_entry).copied();
    if parts.iter().any(|(_, part)| part.role == Role::Member) || lead.is_none() {
        return game_folder(release, &parts, lead);
    }
    let Some((lead, lead_part)) = lead else { return Placed::default() };
    let mut name = file_name(&lead_part.name).to_string();
    let number = number_in_vault(release, lead_part).filter(|_| !arcade::has_sets(&release.system));
    let numbered = |name: &str, number: &str| {
        let (stem, kind) = split_type(name);
        format!("{stem}{number}{kind}")
    };
    if let [_] = parts[..] {
        let renamed_from = number.map(|_| name.clone());
        name = numbered(&name, number.unwrap_or_default());
        return Placed {
            entry: name.clone(),
            files: vec![(lead, name)],
            renamed_from,
            ..Placed::default()
        };
    }

    let disc_starts: Vec<usize> = disc_starts(&parts);
    let mut made = None;
    if lead_part.role != Role::Playlist && disc_starts.len() > 1 {
        match names::disc_name(&name).filter(|_| with_playlists) {
            Some(disc) => {
                name = format!("{}.m3u", disc.rest);
                made = Some(disc_starts.clone());
            }
            None => return side_by_side(&parts, lead),
        }
    }
    let mut others: Vec<(usize, &str)> = parts
        .iter()
        .filter(|(index, _)| made.is_some() || *index != lead)
        .map(|(index, part)| (*index, part.name.as_str()))
        .collect();
    let (stem, kind) = split_type(&name);
    if made.is_none()
        && GENERIC.contains(&stem.to_lowercase().as_str())
        && matches!(descriptors::kind_of(&name), Some(Kind::Cue | Kind::Gdi))
        && let Some(own) = own_folder(release)
    {
        name = format!("{own}{kind}");
    }

    let is_playlist = made.is_some() || lead_part.role == Role::Playlist;
    let rewritable = matches!(descriptors::kind_of(&name), Some(Kind::M3u | Kind::Cue | Kind::Gdi));
    let number = number.filter(|number| rewritable && !split_type(&name).0.ends_with(number));
    let renamed_from = number.filter(|_| made.is_none()).map(|_| name.clone());
    name = numbered(&name, number.unwrap_or_default());
    let stem = split_type(&name).0;
    let same_stem = others.iter().all(|(_, other)| !other.contains('/') && other.starts_with(stem));
    let flat = !is_playlist && (same_stem || !rewritable);
    // A cartridge with a patch or its music isn't a disc, and no launcher wants a folder for it.
    let is_disc = is_playlist || descriptors::kind_of(&name).is_some();
    // The folder that another device had for the discs. This one has its own.
    let shared = if is_playlist || rewritable { shared_folder(&others).len() } else { 0 };
    others.iter_mut().for_each(|(_, other)| *other = &other[shared..]);
    // `Voyage/Disc 1.chd` says the game's name only with its folder, and discs of a game with a
    // number may have the names of the other game's discs.
    let is_full = |name: &str| {
        !name.contains('/') && ((shared == 0 && number.is_none()) || name.starts_with(stem))
    };
    let nested = !others.iter().all(|(_, other)| is_full(other));
    let (entry, folder) = match discs {
        DiscLayout::OneFolder => (format!("{stem}/{name}"), stem.to_string()),
        _ if !is_disc => (name.clone(), String::new()),
        DiscLayout::FolderAsFile => (format!("{name}/{name}"), name.clone()),
        DiscLayout::OwnFolder => (format!("{stem}/{name}"), stem.to_string()),
        _ if flat => (name.clone(), String::new()),
        DiscLayout::Beside => (name.clone(), stem.to_string()),
        // Discs of all games share the hidden folder, so only full file names may lie in it.
        DiscLayout::Hidden if is_playlist && !nested => (name.clone(), ".multi-disc".into()),
        DiscLayout::Hidden => (name.clone(), format!(".multi-disc/{stem}")),
    };
    let mut files: Vec<(usize, String)> =
        others.iter().map(|(index, other)| (*index, join(&folder, other))).collect();
    if made.is_none() {
        files.insert(0, (lead, entry.clone()));
    }
    Placed {
        playlist: made.map(|discs| (entry.clone(), discs)),
        entry,
        files,
        renamed_from,
        ..Placed::default()
    }
}

/// The ` (2)` that a second game with the same file name has in the vault. An export keeps it,
/// so that both games fit into one folder and saves find their game after every export.
fn number_in_vault<'a>(release: &'a Release, lead: &'a Part) -> Option<&'a str> {
    let path = &lead.file.as_ref()?.path;
    // Several files share a folder with the number, and a single file has it in its own name.
    let place = match path.ends_with(&composed(&lead.name)) {
        true => own_folder(release)?,
        false => split_type(file_name(path)).0,
    };
    let number = &place[place.rfind(" (")?..];
    let digits = number.strip_prefix(" (")?.strip_suffix(')')?;
    let is_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    let own = split_type(file_name(&lead.name)).0;
    (is_number && !own.ends_with(number)).then_some(number)
}

/// An installed game keeps its tree and every name in it, and an arcade set the folder with its
/// disks beside it. The names of the parts usually hold the game's folder already.
fn game_folder(
    release: &Release,
    parts: &[(usize, &Part)],
    lead: Option<(usize, &Part)>,
) -> Placed {
    // A second set with the same name lies in a numbered folder of the vault.
    let folder = own_folder(release).filter(|_| !arcade::has_sets(&release.system)).unwrap_or("");
    let files: Vec<(usize, String)> =
        parts.iter().map(|(index, part)| (*index, join(folder, &part.name))).collect();
    let entry = match (lead, files.first()) {
        (Some((_, part)), _) => join(folder, &part.name),
        (None, Some((_, path))) => path.split('/').next().unwrap_or(path).to_string(),
        (None, None) => String::new(),
    };
    Placed { entry, files, locked: true, ..Placed::default() }
}

/// Discs without a playlist on a target that shows none: each is listed by itself.
fn side_by_side(parts: &[(usize, &Part)], lead: usize) -> Placed {
    let files: Vec<(usize, String)> =
        parts.iter().map(|(index, part)| (*index, part.name.clone())).collect();
    let entry =
        files.iter().find(|(index, _)| *index == lead).map_or(String::new(), |f| f.1.clone());
    let starts = disc_starts(parts);
    let single_discs = files.iter().filter(|(index, _)| starts.contains(index));
    let single_discs = single_discs.map(|(_, path)| path.clone()).collect();
    Placed { entry, files, single_discs, ..Placed::default() }
}

/// The part that starts each numbered disc.
fn disc_starts(parts: &[(usize, &Part)]) -> Vec<usize> {
    let mut seen = BTreeSet::new();
    let starts = parts.iter().filter(|(_, part)| {
        matches!(part.role, Role::Disc | Role::Descriptor | Role::Entry)
            && part.disc.is_some_and(|disc| seen.insert(disc))
    });
    starts.map(|(index, _)| *index).collect()
}

/// The game's folder below `roms/<system>/` in the vault, if it has one.
fn own_folder(release: &Release) -> Option<&str> {
    release.parts.iter().find_map(|part| {
        let path = &part.file.as_ref()?.path;
        let folder = path.strip_suffix(composed(&part.name).as_str())?.strip_suffix('/')?;
        folder.split('/').skip(2).last()
    })
}

/// The folder that holds all of these, with a `/` at the end, or nothing.
fn shared_folder<'a>(files: &[(usize, &'a str)]) -> &'a str {
    let Some((_, first)) = files.first() else { return "" };
    let ends = first.rmatch_indices('/').map(|(at, _)| &first[..=at]);
    let mut shared = ends.filter(|folder| files.iter().all(|(_, file)| file.starts_with(folder)));
    shared.next().unwrap_or_default()
}

/// How a file in `folder` names the file `to`.
pub(super) fn relative(folder: &str, to: &str) -> String {
    let from: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let to: Vec<&str> = to.split('/').collect();
    let same = from.iter().zip(&to[..to.len() - 1]).take_while(|(a, b)| a == b).count();
    let mut parts = vec![".."; from.len() - same];
    parts.extend(&to[same..]);
    parts.join("/")
}

/// A playlist or cue sheet with the names that its files have at the destination.
///
/// `moved` holds the name of each part and its new path. `own` is the position of the
/// descriptor in it. Returns the text, and names that lead to none of the parts.
pub(super) fn rewrite(
    bytes: &[u8],
    own: usize,
    moved: &[(&str, &str)],
) -> Result<(Vec<u8>, Vec<String>), descriptors::Error> {
    let (old, new) = moved[own];
    let Some(kind) = descriptors::kind_of(old) else { return Ok((bytes.to_vec(), Vec::new())) };
    let mut unknown = Vec::new();
    let text = descriptors::rewrite(kind, bytes, |reference| {
        let written = reference.path();
        // `disks.zip#one.adf` names a file in an archive.
        let (file, inside) =
            written.split_once('#').map_or((written.as_str(), None), |(f, i)| (f, Some(i)));
        let place = resolve(parent(old), file).filter(|_| !reference.is_absolute());
        let by_path = |wanted: &str| moved.iter().find(|(name, _)| same_name(name, wanted));
        // A path of another computer still names the file.
        let by_name = || {
            let mut named =
                moved.iter().filter(|(name, _)| same_name(file_name(name), file_name(file)));
            named.next().filter(|_| named.next().is_none())
        };
        let name = match place.as_deref().and_then(by_path).or_else(by_name) {
            Some((_, target)) => relative(parent(new), target),
            None => {
                unknown.push(written.clone());
                // The folders above it lead nowhere on another device, and can hold private names.
                reference.is_absolute().then(|| file_name(file).to_string())?
            }
        };
        Some(inside.map_or(name.clone(), |inside| format!("{name}#{inside}")))
    })?;
    Ok((text, unknown))
}

/// Windows and most cards ignore case, so many playlists do as well.
fn same_name(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

#[cfg(test)]
mod tests;
