//! Which folders a launcher uses for its games, pictures and lists, as a proposal. The person
//! sees each folder and can change it, and only then it becomes part of a request.

use super::Request;
use super::check::{Problem, problems};
use super::consoles::follow;
use super::place::Part;
use super::places::{Places, above, parts, usual_folder};
use crate::Result;
use crate::drive::{link_out, resolved};
use crate::vault::Vault;
use formats::read::es_de::folders_in_use;
use formats::rules::Target;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub part: Part,
    /// `None` when the launcher keeps this part elsewhere and nothing here says where.
    pub folder: Option<PathBuf>,
    /// It isn't where an export to the root alone puts it, so the request has to name it.
    pub is_apart: bool,
    pub problem: Option<Problem>,
}

/// The places of a launcher's parts for an export to `root`. Empty for a launcher that keeps
/// everything with its games.
///
/// `chosen` holds what the person chose. Without it the launcher's own settings answer, those in
/// `root` first and then those in `home`, the home folder of this computer.
pub fn propose(
    vault: &Vault,
    target: &'static Target,
    root: &Path,
    home: Option<&Path>,
    chosen: Option<&BTreeMap<Part, PathBuf>>,
) -> Result<Vec<Proposal>> {
    let usual = usual_places(target, root)?;
    let found = match chosen {
        Some(chosen) => chosen.clone(),
        None => in_use(target, root, home, &usual)?,
    };
    let mut proposals = Vec::new();
    for (part, usual) in &usual {
        let folder = found.get(part).or(usual.as_ref()).cloned();
        let is_apart = match (&folder, usual) {
            (Some(folder), Some(usual)) => resolved(folder)? != resolved(usual)?,
            (folder, _) => folder.is_some(),
        };
        proposals.push(Proposal { part: *part, folder, is_apart, problem: None });
    }
    let apart = proposals.iter().filter(|one| one.is_apart);
    let folders = apart.filter_map(|one| Some((one.part, one.folder.clone()?))).collect();
    let request = Request { root: root.into(), folders, ..Request::default() };
    let mut places = Places::new(&request, target)?;
    let followed = follow(&mut places, target, &mut Vec::new(), &mut Vec::new());
    let problems = problems(vault, &places, &followed)?;
    for ((part, _), problem) in places.apart().zip(problems.into_iter().skip(1)) {
        proposals.iter_mut().filter(|one| one.part == part).for_each(|one| one.problem = problem);
    }
    Ok(proposals)
}

/// The folder for a part when the person picks one. Someone who picks the home folder or a whole
/// card means the launcher's usual folder inside it, if that is there.
pub fn choose(target: &Target, part: Part, picked: &Path) -> PathBuf {
    let usual = usual_folder(target, part).unwrap_or_default();
    // `retrodeck/ES-DE/gamelists`, `ES-DE/gamelists` and `gamelists` all count.
    let starts = [0].into_iter().chain(usual.match_indices('/').map(|(at, _)| at + 1));
    let mut inside = starts.filter(|_| !usual.is_empty()).map(|at| picked.join(&usual[at..]));
    let is_itself = picked.ends_with(usual);
    inside.find(|folder| !is_itself && folder.is_dir()).unwrap_or_else(|| picked.into())
}

/// Where an export to `root` alone puts each part. `None` for one that it can't reach.
fn usual_places(target: &'static Target, root: &Path) -> Result<Vec<(Part, Option<PathBuf>)>> {
    let request = Request { root: root.into(), ..Request::default() };
    let mut places = Places::new(&request, target)?;
    let mut stops = Vec::new();
    let followed = follow(&mut places, target, &mut Vec::new(), &mut stops);
    let folder = |part| {
        let path = match part {
            Part::Games => stops.is_empty().then_some(&followed.roms.path),
            Part::Pictures => followed.media.first().map(|slot| &slot.path),
            _ => followed.lists.first(),
        };
        path.map(|path| above(path)).filter(|path| places.link_out(path).is_none())
    };
    Ok(parts(target).map(|part| (part, folder(part).map(|path| root.join(path)))).collect())
}

/// The folders that the launcher really uses, as far as its settings or links say.
fn in_use(
    target: &Target,
    root: &Path,
    home: Option<&Path>,
    usual: &[(Part, Option<PathBuf>)],
) -> Result<BTreeMap<Part, PathBuf>> {
    let mut found = BTreeMap::new();
    for (part, _) in usual {
        let folder = set_folder(target, root, *part).or_else(|| {
            let link = link_out(root, usual_folder(target, *part)?)?;
            link.is_dir().then_some(link)
        });
        found.extend(folder.map(|folder| (*part, folder)));
    }
    // A memory card says nothing about the lists. The launcher on this computer does, if it takes
    // its games from the card.
    if let Some(home) = home
        && resolved(home)? != resolved(root)?
        && let Some(games) = set_folder(target, home, Part::Games)
        && resolved(&games)?.starts_with(resolved(root)?)
    {
        for (part, _) in usual {
            let usual_there = || home.join(usual_folder(target, *part).unwrap_or_default());
            let folder = set_folder(target, home, *part).unwrap_or_else(usual_there);
            if folder.is_dir() {
                found.entry(*part).or_insert(folder);
            }
        }
    }
    // EmuDeck reaches its lists through a link. The person should see where they are.
    for folder in found.values_mut().filter(|folder| folder.is_symlink()) {
        if let Ok(real) = folder.canonicalize() {
            *folder = real;
        }
    }
    Ok(found)
}

/// The folder that the settings in a home folder name for a part.
fn set_folder(target: &Target, home: &Path, part: Part) -> Option<PathBuf> {
    let usual = usual_folder(target, part)?;
    let set = folders_in_use(home, &target.product).into_iter().filter_map(|(name, place)| {
        let moved = target.moved_by.get(&name)?;
        let rest = usual.strip_prefix(moved.as_str())?;
        let rest = rest.strip_prefix('/').or(rest.is_empty().then_some(rest))?;
        Some((moved.len(), if rest.is_empty() { place } else { place.join(rest) }))
    });
    set.max_by_key(|(length, _)| *length).map(|(_, place)| place)
}
