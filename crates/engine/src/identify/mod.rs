//! Finds the console of a game: from its content, then from its folder, then from its type.
//! When these don't settle it there are candidates and no answer.

pub mod chd;
pub mod content;
mod disc;
mod sfo;
#[cfg(test)]
mod tests;
pub mod types;

use crate::group::discs::MAX_SHEET;
use crate::group::{Consoles, Game, Part, Role};
use crate::scan::{FoundFile, Scan, file_name, note, parent, resolve};
use content::{Content, read_at, sniff};
use formats::descriptors;
use formats::model::Note;
use formats::systems;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Cursor, Read};

/// What settled the console, or what the candidates come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Evidence {
    Content,
    Folder,
    FileType,
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Identity {
    /// `None` when it must be asked.
    pub system: Option<String>,
    /// The likeliest first, `system` included.
    pub candidates: Vec<String>,
    pub evidence: Evidence,
    /// For the person, such as `PlayStation disc ABCD-12345`.
    pub reason: String,
    /// Ids found in the content, with the number of their disc.
    pub serials: Vec<(Option<u32>, String)>,
    pub notes: Vec<Note>,
}

/// The folders whose name is that of a console, such as `snes` or `PS1`. Below one, a name
/// means something else: `dos/Doom` is a game and `snes/Arcade` a genre.
pub fn console_folders(scan: &Scan) -> Consoles {
    let folders: BTreeSet<&str> = scan
        .files
        .iter()
        .flat_map(|file| above(&file.path))
        .filter(|folder| !folder.is_empty())
        .collect();
    let mut found = Consoles::new();
    for folder in folders {
        if let Some(system) =
            systems::find(file_name(folder)).filter(|_| console_of(folder, &found).is_none())
        {
            found.insert(folder.to_string(), system.id.to_string());
        }
    }
    // The chosen folder itself counts for everything that no other folder settles.
    let root = scan.root.file_name().and_then(|name| systems::find(name.to_str()?));
    found.extend(root.map(|system| (String::new(), system.id.to_string())));
    found
}

pub fn identify(scan: &Scan, game: &Game, consoles: &Consoles) -> Identity {
    let mut identity = Identity {
        system: None,
        candidates: Vec::new(),
        evidence: Evidence::Nothing,
        reason: String::new(),
        serials: Vec::new(),
        notes: Vec::new(),
    };
    let contents = contents(scan, game);
    for (part, content) in &contents {
        if let Some(serial) = &content.serial {
            let known = identity.serials.iter().any(|(disc, _)| *disc == part.disc);
            if !known {
                identity.serials.push((part.disc, serial.clone()));
            }
        }
        if let Some((code, text)) = &content.problem {
            identity.notes.push(note(code, scan.full_path(&part.path), text));
        }
    }
    let content = contents
        .into_iter()
        .map(|(_, content)| content)
        .find(|content| !content.systems.is_empty());
    let folder = console_of(&game.entry, consoles);
    decide(&mut identity, content, folder, &file_types(scan, game));
    identity
}

fn decide(
    identity: &mut Identity,
    content: Option<Content>,
    folder: Option<&str>,
    file_types: &[String],
) {
    let mut answer = |evidence, system: Option<&str>, candidates: &[&str], reason: String| {
        identity.evidence = evidence;
        identity.system = system.map(str::to_string);
        identity.candidates = candidates.iter().map(|id| id.to_string()).collect();
        identity.reason = reason;
    };
    let folder_reason = |folder: &str| format!("in the folder for {}", name_of(folder));
    if let Some(content) = content {
        let serial = content.serial.iter().map(|serial| format!(" {serial}"));
        let what: String = std::iter::once(content.format.to_string()).chain(serial).collect();
        // A folder may pick one of the consoles that share a format.
        let picked = folder.filter(|folder| content.systems.contains(folder) || !content.sure);
        match picked {
            Some(folder) if !content.sure => {
                answer(
                    Evidence::Folder,
                    Some(folder),
                    &[folder],
                    format!("{what}, {}", folder_reason(folder)),
                );
            }
            Some(folder) => answer(Evidence::Content, Some(folder), &[folder], what),
            None if content.sure => {
                answer(Evidence::Content, Some(content.systems[0]), &content.systems[..1], what);
            }
            None => answer(Evidence::Content, None, &content.systems, what),
        }
        return;
    }
    let mut consoles: Vec<&str> = Vec::new();
    for console in file_types.iter().flat_map(|file_type| types::consoles(file_type)) {
        if !consoles.contains(&console) {
            consoles.push(console);
        }
    }
    match (folder, consoles.as_slice()) {
        // A `.gba` file in a folder for the SNES: one of the two is wrong.
        (Some(folder), [only])
            if folder != *only
                && !file_types.iter().any(|file_type| types::accepts(folder, file_type)) =>
        {
            let reason = format!("a file for {}, but {}", name_of(only), folder_reason(folder));
            answer(Evidence::Folder, None, &[folder, only], reason);
        }
        (Some(folder), _) => {
            answer(Evidence::Folder, Some(folder), &[folder], folder_reason(folder))
        }
        (None, []) => {}
        (None, [only]) => {
            answer(
                Evidence::FileType,
                Some(only),
                &consoles,
                "file type of one console".to_string(),
            );
        }
        (None, _) => {
            answer(Evidence::FileType, None, &consoles, "file type of several consoles".to_string())
        }
    }
}

fn name_of(system: &str) -> &str {
    systems::get(system).map_or(system, |system| system.name)
}

/// The console of a folder whose name says nothing, when all its known games agree, and why.
pub fn suggest_folder(games: &[Identity]) -> Option<(String, String)> {
    let mut reasons: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for game in games.iter().filter(|game| game.evidence != Evidence::Nothing) {
        if let Some(system) = &game.system {
            reasons.entry(system).or_default().push(&game.reason);
        }
    }
    let (system, reasons) = reasons.pop_first().filter(|_| reasons.is_empty())?;
    let shown = reasons.iter().take(3).copied().collect::<Vec<_>>().join(", ");
    Some((system.to_string(), format!("{} of {} games: {shown}", reasons.len(), games.len())))
}

/// Games whose archives hold the same files, however they were packed, as positions in `games`.
pub fn same_content(scan: &Scan, games: &[Game]) -> Vec<Vec<usize>> {
    let mut sets: BTreeMap<Vec<(u32, u64)>, Vec<usize>> = BTreeMap::new();
    for (index, game) in games.iter().enumerate() {
        let members = scan.find(&game.entry).and_then(|file| file.members.as_ref());
        let sums = members.and_then(|members| {
            let mut sums: Vec<_> = members
                .iter()
                .map(|member| Some((member.crc32?, member.size)))
                .collect::<Option<_>>()?;
            sums.sort_unstable();
            Some(sums)
        });
        if let Some(sums) = sums.filter(|sums: &Vec<_>| !sums.is_empty()) {
            sets.entry(sums).or_default().push(index);
        }
    }
    sets.into_values().filter(|games| games.len() > 1).collect()
}

/// The folders above a file or folder, the nearest first and the root last.
fn above(path: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(path), |path| (!path.is_empty()).then(|| parent(path))).skip(1)
}

fn console_of<'a>(path: &str, consoles: &'a Consoles) -> Option<&'a str> {
    above(path).find_map(|folder| consoles.get(folder)).map(String::as_str)
}

/// What the bytes of the game say, one answer per disc.
fn contents<'a>(scan: &Scan, game: &'a Game) -> Vec<(&'a Part, Content)> {
    let sfo =
        game.parts.iter().find(|part| file_name(&part.path).eq_ignore_ascii_case("PARAM.SFO"));
    if let Some(content) =
        sfo.and_then(|part| Some((part, unpacked(scan, part, game.system.as_deref())?)))
    {
        return vec![content];
    }
    if let Some(system) = game.system.as_deref().and_then(systems::get) {
        let content = Content::sure(system.name, &[system.id]);
        return game.parts.first().map(|part| (part, content)).into_iter().collect();
    }
    let mut found: Vec<(&Part, Content)> = Vec::new();
    for part in
        game.parts.iter().filter(|part| matches!(part.role, Role::Entry | Role::Track | Role::Disc))
    {
        let done = |(other, content): &(&Part, Content)| {
            other.disc == part.disc && !content.systems.is_empty()
        };
        if found.iter().any(done) {
            continue;
        }
        found.extend(of_part(scan, game, part).map(|content| (part, content)));
    }
    found
}

/// An installed PlayStation title, by the id in its details.
fn unpacked(scan: &Scan, part: &Part, system: Option<&str>) -> Option<Content> {
    let mut file = File::open(scan.full_path(&part.path)).ok()?;
    let data = read_at(&mut file, 0, sfo::MAX_SIZE);
    let id = sfo::value(&data, "TITLE_ID")?;
    let content = match system {
        Some(system) => Content::sure("unpacked game", &[systems::get(system)?.id]),
        None if id.starts_with("CUSA") || id.starts_with("PPSA") => {
            Content::sure("unpacked game", &["ps4"])
        }
        None if id.starts_with("PCS") => Content::sure("unpacked game", &["psvita"]),
        None => Content::maybe("unpacked game", &["ps4", "psvita"]),
    };
    Some(content.serial(Some(id)))
}

fn of_part(scan: &Scan, game: &Game, part: &Part) -> Option<Content> {
    let found = scan.find(&part.path)?;
    if found.members.is_some() {
        return of_archive(scan, found);
    }
    let mut file = File::open(scan.full_path(&part.path)).ok()?;
    if let Some(content) = sniff(&mut file, found.size, &part.path) {
        return Some(content);
    }
    // The first track of an image can be sound, as on PC Engine CDs.
    data_tracks(scan, game, part).into_iter().find_map(|start| disc::sniff(&mut file, start))
}

/// The largest file of a zip that could be a game. Only its start is unpacked.
fn of_archive(scan: &Scan, found: &FoundFile) -> Option<Content> {
    let members = found
        .members
        .as_ref()?
        .iter()
        .filter(|member| types::is_game(&types::type_of(&member.name)));
    let member = members.max_by_key(|member| member.size)?;
    let mut zip = zip::ZipArchive::new(File::open(scan.full_path(&found.path)).ok()?).ok()?;
    let mut start = Vec::new();
    zip.by_index(member.index).ok()?.take(1 << 17).read_to_end(&mut start).ok()?;
    sniff(&mut Cursor::new(start), member.size, &member.name)
}

/// Bytes at which the data tracks of an image start, from the sheet that describes it.
fn data_tracks(scan: &Scan, game: &Game, image: &Part) -> Vec<u64> {
    let mut starts = Vec::new();
    for sheet in
        game.parts.iter().filter(|part| part.role == Role::Descriptor && part.disc == image.disc)
    {
        let name = file_name(&sheet.path);
        let Some(kind) = descriptors::kind_of(name) else { continue };
        if scan.find(&sheet.path).is_none_or(|file| file.size > MAX_SHEET) {
            continue;
        }
        let Ok(bytes) = std::fs::read(scan.full_path(&sheet.path)) else { continue };
        for reference in descriptors::parse(kind, name, &bytes).unwrap_or_default() {
            let path = resolve(parent(&sheet.path), &reference.path()).unwrap_or_default();
            if !path.eq_ignore_ascii_case(&image.path) {
                continue;
            }
            for track in reference.tracks.iter().filter(|track| !track.mode.starts_with("AUDIO")) {
                let size = track
                    .mode
                    .rsplit('/')
                    .next()
                    .and_then(|size| size.parse().ok())
                    .unwrap_or(2352u64);
                let start = track.indexes.iter().find(|(index, _)| *index == 1);
                starts.extend(start.map(|(_, frames)| u64::from(*frames) * size));
            }
        }
    }
    starts
}

/// The file types that can tell something about the console.
fn file_types(scan: &Scan, game: &Game) -> Vec<String> {
    let members =
        scan.find(&game.entry).and_then(|file| file.members.as_deref()).unwrap_or_default();
    let mut cartridges: Vec<String> =
        members.iter().map(|member| types::type_of(&member.name)).collect();
    cartridges.retain(|file_type| types::is_cartridge(file_type));
    if !cartridges.is_empty() {
        return cartridges;
    }
    let is_program =
        |part: &&Part| matches!(types::type_of(&part.path).as_str(), "exe" | "com" | "bat");
    let named = |part: &&Part| matches!(part.role, Role::Entry | Role::Disc | Role::Descriptor);
    let part = game.parts.iter().find(named).or_else(|| game.parts.iter().find(is_program));
    part.map(|part| types::type_of(&part.path)).into_iter().collect()
}
