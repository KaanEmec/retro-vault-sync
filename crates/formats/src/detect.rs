//! Which product a folder holds. It only looks at names and a few small files, and never
//! at anything a rule file or `data/products.toml` doesn't name.

mod signs;
#[cfg(test)]
mod tests;

use crate::rules::{self, Sign, Target};
use crate::{read, systems};
use serde::{Deserialize, Serialize};
use signs::{Probe, fits};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// A library or a card that was recognised.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    /// `Target::product`, an id from `data/products.toml`, or `folders` for plain folders.
    pub product: String,
    /// For the screen, such as `ES-DE`.
    pub name: String,
    /// Rule files that fit, such as `es-de-linux` and `es-de-macos`. Empty when the app can't
    /// write for the product. For plain folders: the targets that name their folders like this.
    pub targets: Vec<String>,
    /// The folder that paths in the rule files start at, such as the home folder or the card.
    pub root: PathBuf,
    /// The folder that the person chose. `root` can be above it or below it.
    #[serde(default)]
    pub chosen: PathBuf,
    pub version: Option<String>,
    /// What was seen, relative to `root`, such as `ES-DE/settings/es_settings.xml`.
    pub evidence: Vec<String>,
    /// Only counts when no other product was recognised.
    #[serde(default)]
    pub is_weak: bool,
    /// False for products that are only recognised.
    pub can_read: bool,
    /// The product inside this one, such as ES-DE inside EmuDeck.
    pub inside: Option<Box<Found>>,
    /// Answers to [`crate::read::ReadError::FolderMissing`]: the folder as the settings name it,
    /// and where it is on this computer. Empty after detection.
    pub moved: BTreeMap<String, PathBuf>,
}

/// One entry of `data/products.toml`, which explains the keys.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Product {
    id: String,
    name: String,
    #[serde(default)]
    inside: Vec<String>,
    #[serde(default)]
    places: Vec<String>,
    #[serde(default)]
    weak: bool,
    #[serde(default)]
    not_from_below: bool,
    #[serde(default, rename = "sign")]
    signs: Vec<Sign>,
}

/// The products of the rule files first, then the others.
static PRODUCTS: LazyLock<Vec<Product>> = LazyLock::new(|| {
    #[derive(Deserialize)]
    struct List {
        product: Vec<Product>,
    }
    // The file is part of the program, and every test of this module reads it.
    let list: List = toml::from_str(include_str!("../../../data/products.toml"))
        .unwrap_or_else(|e| panic!("data/products.toml: {e}"));
    let mut products = list.product;
    for target in rules::all().iter().rev().filter(|t| !t.detect.is_empty()) {
        if !products.iter().any(|p| p.id == target.product) {
            let (id, name) = (target.product.clone(), target.name.clone());
            products.insert(0, Product { id, name, ..Product::default() });
        }
    }
    products
});

/// How far above the chosen folder a library can start. A console folder in `Emulation/roms`
/// is three below the card, and games lie deeper still.
const LEVELS_UP: usize = 6;

/// The name of a product for the screen, such as `ES-DE` for `es-de`.
pub fn product_name(id: &str) -> Option<&'static str> {
    PRODUCTS.iter().find(|product| product.id == id).map(|product| product.name.as_str())
}

/// Whether [`detect`] can find libraries of this product. Any folder can be read as plain folders.
pub(crate) fn recognises(product: &str) -> bool {
    product == "folders" || PRODUCTS.iter().any(|known| known.id == product)
}

/// Looks at the chosen folder, the folders above it and one level down. The best match is first.
///
/// Several results are a question for the person, see [`choose`]. There is always at least one
/// result, because any folder can be read as plain folders.
pub fn detect(chosen: &Path) -> Vec<Found> {
    let mut probe = Probe::default();
    let mut candidates = Vec::new();
    for (level, root) in chosen.ancestors().take(LEVELS_UP + 1).enumerate() {
        candidates.extend(products_at(&mut probe, root, level, chosen));
    }
    for child in folders_below(&mut probe, chosen) {
        candidates.extend(products_at(&mut probe, &child, 0, &child));
    }
    let mut found = nest(without_repeats(candidates));
    if !found.iter().any(|f| f.can_read) {
        found.extend(plain_folders(&mut probe, chosen, found.is_empty()));
    }
    found.iter_mut().for_each(|found| found.chosen = chosen.to_path_buf());
    found
}

/// Whether the folder is, or is part of, one of these products.
pub fn lies_in(folder: &Path, products: &[String]) -> bool {
    let mut probe = Probe::default();
    let named: Vec<_> = PRODUCTS.iter().filter(|product| products.contains(&product.id)).collect();
    folder.ancestors().any(|root| {
        named.iter().filter(|product| owns(product, root, folder)).any(|product| {
            product.signs.iter().any(|sign| probe.check(sign, root, &mut Found::default()))
        })
    })
}

/// The first launcher among the results of [`detect`] that `fits`, and the other launchers, for the
/// person to take instead. When none fits, the first result is the best there is.
pub fn choose(mut found: Vec<Found>, fits: impl Fn(&Found) -> bool) -> (Found, Vec<Found>) {
    // Plain folders are what is left without a launcher, and game lists in the folders of one
    // that can't be read are its own.
    let is_own = |weak: &Found, all: &[Found]| {
        let mut others = all.iter().filter(|other| !other.is_weak);
        weak.is_weak && others.any(|other| holds(other, weak))
    };
    let all = found.clone();
    let is_launcher = |one: &Found| one.product != "folders" && !is_own(one, &all);
    let first = found.iter().position(|one| is_launcher(one) && fits(one)).unwrap_or(0);
    let chosen = found.remove(first);
    let mut others: Vec<Found> = Vec::new();
    for one in found.into_iter().filter(is_launcher) {
        // One place that fits two names, such as ArkOS and dArkOS, isn't two launchers.
        let is_same = |other: &Found| other.root == one.root && other.evidence == one.evidence;
        if !is_same(&chosen) && !others.iter().any(is_same) {
            others.push(one);
        }
    }
    (chosen, others)
}

/// Folders directly below, without links and hidden ones.
fn folders_below(probe: &mut Probe, folder: &Path) -> Vec<PathBuf> {
    let names = probe.names(folder);
    let paths = names.iter().filter(|name| !name.starts_with('.')).map(|name| folder.join(name));
    paths.filter(|path| path.symlink_metadata().is_ok_and(|m| m.is_dir())).collect()
}

/// The products whose signs are in `root` and that the chosen folder belongs to.
fn products_at(probe: &mut Probe, root: &Path, level: usize, chosen: &Path) -> Vec<Found> {
    let mut all = Vec::new();
    let counts = |product: &&Product| {
        owns(product, root, chosen) && !(product.not_from_below && root != chosen)
    };
    for product in PRODUCTS.iter().filter(counts) {
        let mut found = Found {
            product: product.id.clone(),
            name: product.name.clone(),
            root: root.to_path_buf(),
            is_weak: product.weak,
            can_read: read::can_read(&product.id),
            ..Found::default()
        };
        for target in rules::all().iter().filter(|t| t.product == product.id) {
            if target.detect.iter().any(|sign| probe.check(sign, root, &mut found)) {
                found.targets.push(target.id.clone());
            }
        }
        keep_near(&mut found.targets, root, chosen);
        // Looking into every folder beside the ones above would be slow and prove nothing.
        let near = |sign: &&Sign| level < 2 || !sign.all.iter().any(|path| path.starts_with('*'));
        let mut fits = !found.targets.is_empty();
        for sign in product.signs.iter().filter(near) {
            // Another sign can still name the version.
            if !fits || found.version.is_none() {
                fits |= probe.check(sign, root, &mut found);
            }
        }
        // The settings of a launcher in the home folder say nothing about the other folders there.
        found.is_weak |= product.weak && level > 0;
        // One console folder in a folder of other things isn't a library that starts there.
        if fits && !(found.is_weak && level > 0 && consoles_in(probe, root).len() < 2) {
            all.push(found);
        }
    }
    all
}

/// A home folder can hold two installs of one launcher, such as RetroArch and its Flatpak. When
/// the person chose the folder of one, the other isn't meant.
fn keep_near(targets: &mut Vec<String>, root: &Path, chosen: &Path) {
    let is_near = |id: &String| {
        let paths = rules::get(id).into_iter().flat_map(Target::templates);
        // The folder around the first name that differs between consoles or games.
        let mut folders = paths.map(|path| match path.split_once('{') {
            Some((fixed, _)) => root.join(fixed.rsplit_once('/').map_or("", |(folder, _)| folder)),
            None => root.join(path),
        });
        folders.any(|folder| folder.starts_with(chosen) || chosen.starts_with(&folder))
    };
    if targets.iter().any(is_near) {
        targets.retain(is_near);
    }
}

/// Whether a folder at or below `root` is part of the product. A home folder with ES-DE in it
/// holds a lot that has nothing to do with games.
fn owns(product: &Product, root: &Path, folder: &Path) -> bool {
    let Ok(below) = folder.strip_prefix(root) else { return false };
    let Some(first) = below.components().next() else { return true };
    let first = first.as_os_str().to_string_lossy();
    let targets: Vec<&Target> = rules::all().iter().filter(|t| t.product == product.id).collect();
    if targets.is_empty() && product.places.is_empty() {
        return true;
    }
    let signs = targets.iter().flat_map(|t| &t.detect).chain(&product.signs);
    let mut paths = signs
        .flat_map(|sign| &sign.all)
        .chain(&product.places)
        .map(String::as_str)
        .chain(targets.iter().flat_map(|t| t.templates()));
    paths.any(|path| {
        let start = path.split('/').next().unwrap_or(path);
        start.contains('{') || fits(start, &first)
    })
}

fn product(found: &Found) -> &'static Product {
    PRODUCTS.iter().find(|p| p.id == found.product).expect("every candidate comes from the list")
}

fn holds(outer: &Found, inner: &Found) -> bool {
    owns(product(outer), &outer.root, &inner.root)
}

/// Drops a second find of the same library, and weak ones where a better one is known.
fn without_repeats(mut candidates: Vec<Found>) -> Vec<Found> {
    let all = candidates.clone();
    candidates.retain(|this| {
        !all.iter().any(|other| {
            let repeat = other.product == this.product && other.root != this.root;
            let better = this.is_weak && !other.is_weak && (other.can_read || !this.can_read);
            (repeat || better) && holds(other, this)
        })
    });
    candidates.sort_by_key(|f| (f.is_weak, f.root.components().count()));
    candidates
}

/// Puts ES-DE into EmuDeck and players into their firmware.
fn nest(candidates: Vec<Found>) -> Vec<Found> {
    let mut nested = Vec::new();
    let mut results = candidates.clone();
    for outer in &mut results {
        let mut inner: Vec<&Found> = candidates
            .iter()
            .filter(|f| product(f).inside.contains(&outer.product) && holds(outer, f))
            .collect();
        // RetroDECK's own ES-DE lies deeper than one that is installed beside it.
        inner.sort_by_key(|f| (f.product != "es-de", Reverse(f.root.components().count())));
        let Some(first) = inner.first().copied() else { continue };
        inner.retain(|f| f.product != first.product || f.root == first.root);
        nested.extend(inner.into_iter().cloned());
        outer.inside = Some(Box::new(first.clone()));
    }
    results.retain(|f| !nested.iter().any(|n| (&n.product, &n.root) == (&f.product, &f.root)));
    results
}

/// Usual names of a folder with nothing but artwork.
const ARTWORK: [&str; 5] = ["artwork", "downloaded_media", "images", "imgs", "media"];

/// Console folders without anything that names a product. Every target whose folder names fit
/// best is listed, so that the person can say which one it was.
fn plain_folders(probe: &mut Probe, chosen: &Path, always: bool) -> Vec<Found> {
    let has_consoles = |probe: &mut Probe, root: &PathBuf| !consoles_in(probe, root).is_empty();
    let here = chosen.to_path_buf();
    let is_console =
        here.file_name().is_some_and(|name| systems::is_known(&name.to_string_lossy()));
    let mut roots = Vec::new();
    if is_console || has_consoles(probe, &here) {
        roots.push(here);
    } else {
        roots = folders_below(probe, chosen);
        roots.retain(|root| has_consoles(probe, root));
        // Artwork is sorted by console as well.
        roots.sort_by_key(|root| {
            let name = root.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            ARTWORK.contains(&name.as_str())
        });
        if roots.is_empty() && always {
            roots.push(here);
        }
    }
    let found = roots.into_iter().map(|root| {
        let evidence = consoles_in(probe, &root);
        Found {
            product: "folders".into(),
            name: "Plain folders".into(),
            targets: targets_naming(&evidence),
            root,
            evidence,
            is_weak: true,
            can_read: true,
            ..Found::default()
        }
    });
    found.collect()
}

/// Names of the console folders directly in a folder.
fn consoles_in(probe: &mut Probe, root: &Path) -> Vec<String> {
    let folders = folders_below(probe, root);
    let names = folders.iter().filter_map(|f| Some(f.file_name()?.to_string_lossy().into_owned()));
    names.filter(|name| systems::is_known(name)).collect()
}

/// The targets that spell the most of these folder names exactly like this. Every table counts,
/// also one of a launcher with signs of its own such as Recalbox: the folders can be a copy from
/// it. When several fit, the import asks. The table of a server doesn't count, because the
/// app can't import from one yet: RomM alone would turn `ngc` into GameCube, which other launchers
/// use for Neo Geo Pocket Color.
fn targets_naming(names: &[String]) -> Vec<String> {
    let mut best = (1, Vec::new());
    let counts = |target: &&Target| {
        recognises(&target.product) && !target.runs_on.contains(&"server".into())
    };
    for target in rules::all().iter().filter(counts) {
        let Some(folders) = systems::folders(&target.folders) else { continue };
        let spelt = |name: &&String| {
            folders.iter().any(|f| f.name == **name || f.also.contains(&name.as_str()))
        };
        let count = names.iter().filter(spelt).count();
        if count > best.0 {
            best = (count, Vec::new());
        }
        if count == best.0 {
            best.1.push(target.id.clone());
        }
    }
    best.1
}
