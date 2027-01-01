//! Artwork that no list mentions: which game it belongs to, and how sure that is.

use super::source::{FoundGame, FoundMedia, Group, SourceFile, listed_media, source_file};
use crate::scan::{FoundFile, Scan};
use formats::model::{Field, MediaType, SourceMedia};
use formats::names::{self, title_key};
use formats::paths::{extension, file_name, stem};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// A picture, video or manual that isn't linked to a game yet.
#[derive(Debug, Clone)]
pub(super) struct Picture {
    pub file: SourceFile,
    pub kind: MediaType,
    /// Whole path without the file type, in lower case and with `/`.
    stem: String,
    /// From the folder the person named. It goes before artwork that lies around.
    chosen: bool,
}

/// Artwork that needs an answer.
#[derive(Debug, Clone)]
pub(super) struct Loose {
    pub file: SourceFile,
    pub kind: MediaType,
    /// Position of the game that is suggested. `None` when nothing fits or several do.
    pub game: Option<usize>,
}

/// Folder names of launchers and what the pictures in them show. Letters and digits only.
#[rustfmt::skip]
const FOLDERS: &[(MediaType, &[&str])] = &[
    (MediaType::Cover, &["covers", "cover", "boxart", "boxarts", "namedboxarts", "box2d", "boxfront", "imgs"]),
    (MediaType::BackCover, &["backcovers", "backcover", "boxback"]),
    (MediaType::Box3d, &["3dboxes", "3dbox", "box3d"]),
    (MediaType::PhysicalMedia, &["physicalmedia", "cartridges", "cartridge", "discs"]),
    (MediaType::Screenshot, &["screenshots", "screenshot", "snaps", "snap", "namedsnaps"]),
    (MediaType::TitleScreen, &["titlescreens", "titlescreen", "titleshots", "titles", "namedtitles"]),
    (MediaType::Logo, &["logos", "logo", "marquees", "marquee", "wheels", "wheel", "namedlogos"]),
    (MediaType::Fanart, &["fanart", "fanarts", "backgrounds", "background"]),
    (MediaType::Mix, &["miximages", "mixes", "mix"]),
    (MediaType::Bezel, &["bezels", "bezel"]),
    (MediaType::Map, &["maps", "map"]),
];

/// What a file type is, or `None` when it is no artwork. Pictures count as covers.
pub(super) fn type_of(path: &Path) -> Option<MediaType> {
    kind_of(&extension(&path.to_string_lossy()))
}

/// The same for a file that the source names, and the type for its copy.
pub(super) fn listed_type(path: &Path) -> Option<(MediaType, String)> {
    let file_type = file_type(path);
    Some((kind_of(&file_type)?, file_type))
}

fn kind_of(file_type: &str) -> Option<MediaType> {
    match file_type {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "qoi" => Some(MediaType::Cover),
        "mp4" | "mkv" | "avi" | "webm" | "mov" | "m4v" => Some(MediaType::Video),
        "pdf" | "cbz" => Some(MediaType::Manual),
        _ => None,
    }
}

/// The type in a file's name. OpenEmu's pictures and those in Skyscraper's cache have none, so there
/// the first bytes tell.
fn file_type(path: &Path) -> String {
    let named = extension(&path.to_string_lossy());
    if !named.is_empty() {
        return named;
    }
    let mut head = [0; 12];
    let read = File::open(path).and_then(|mut file| file.read(&mut head)).unwrap_or(0);
    let found = match &head[..read] {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, 0xFF, ..] => "jpg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => "webp",
        [b'B', b'M', ..] => "bmp",
        [b'%', b'P', b'D', b'F', ..] => "pdf",
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "mp4",
        _ => "",
    };
    found.to_string()
}

pub(super) fn picture(scan: &Scan, file: &FoundFile, chosen: bool) -> Option<Picture> {
    let folders = file.path.split('/').rev().skip(1).map(plain);
    let root = scan.root.file_name().map(|name| plain(&name.to_string_lossy()));
    let by_folder = || {
        folders.chain(root).find_map(|folder| {
            FOLDERS
                .iter()
                .find(|(_, names)| names.contains(&folder.as_str()))
                .map(|(kind, _)| *kind)
        })
    };
    let kind = match type_of(Path::new(&file.path))? {
        MediaType::Cover => by_folder().unwrap_or(MediaType::Cover),
        kind => kind,
    };
    Some(Picture::of(source_file(scan, file), kind, chosen))
}

/// One that the reader found, but not a game for it.
pub(super) fn unsure(media: &SourceMedia) -> Option<Picture> {
    Some(Picture::of(listed_media(media, &[])?.file, media.kind, false))
}

impl Picture {
    fn of(file: SourceFile, kind: MediaType, chosen: bool) -> Picture {
        let path = file.path.to_string_lossy().replace('\\', "/").to_lowercase();
        Picture { kind, stem: stem(&path).to_string(), chosen, file }
    }
}

fn plain(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase()
}

/// All artwork of the folder that the person named.
pub(super) fn among(scan: &Scan) -> Vec<Picture> {
    scan.files.iter().filter_map(|file| picture(scan, file, true)).collect()
}

/// How well a picture fits a game, best last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Fit {
    chosen: bool,
    /// How many parts of the path agree, two for `Sea/Voyage`.
    depth: usize,
}

/// Links every picture whose name leads to exactly one game. The rest is returned: pictures
/// that fit a game equally well, that only have a similar title, or that fit no game.
pub(super) fn attach(
    games: &mut [FoundGame],
    groups: &[Group],
    pictures: Vec<Picture>,
) -> Vec<Loose> {
    let names = Names::of(games, groups);
    let mut loose = Vec::new();
    let mut fitting: HashMap<(usize, MediaType), Vec<(Fit, Picture)>> = HashMap::new();
    for picture in pictures {
        match names.exact(&picture) {
            Some((game, fit)) => {
                fitting.entry((game, picture.kind)).or_default().push((fit, picture));
            }
            None => {
                let game = names.similar(&picture);
                loose.push(Loose { file: picture.file, kind: picture.kind, game });
            }
        }
    }
    for ((game, kind), mut pictures) in fitting {
        pictures.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.file.path.cmp(&y.file.path)));
        let has_main = games[game].media.iter().any(|media| media.kind == kind);
        let best = pictures[0].0;
        let is_tie = !has_main && pictures.iter().filter(|(fit, _)| *fit == best).count() > 1;
        for (fit, picture) in pictures {
            if is_tie && fit == best {
                loose.push(Loose { file: picture.file, kind, game: Some(game) });
            } else {
                let (region, unnamed) = (None, None);
                games[game].media.push(FoundMedia {
                    file: picture.file,
                    kind,
                    smaller: false,
                    alternative: false,
                    region,
                    unnamed,
                });
            }
        }
    }
    loose.sort_by(|a, b| a.file.path.cmp(&b.file.path));
    loose
}

/// Games by the names a picture can have.
struct Names<'a> {
    /// By file name without type. With it the path below the console's folder.
    exact: HashMap<String, Vec<(usize, String)>>,
    titles: HashMap<String, Vec<(usize, String)>>,
    games: &'a [FoundGame],
    /// Folder name and console of every group, in lower case.
    consoles: Vec<[String; 2]>,
    any_console: HashSet<String>,
}

impl<'a> Names<'a> {
    fn of(games: &'a [FoundGame], groups: &'a [Group]) -> Names<'a> {
        let consoles: Vec<[String; 2]> = groups
            .iter()
            .map(|g| [g.folder.to_lowercase(), g.system.clone().unwrap_or_default()])
            .collect();
        let any_console = consoles.iter().flatten().filter(|n| !n.is_empty()).cloned().collect();
        let (exact, titles) = (HashMap::new(), HashMap::new());
        let mut names = Names { exact, titles, games, consoles, any_console };
        for (index, game) in games.iter().enumerate() {
            let entry = &game.entries[0];
            let path = entry.key.strip_prefix(&entry.folder).unwrap_or(&entry.key);
            let path = path.trim_start_matches('/').to_lowercase();
            // A folder `Voyage.m3u` has pictures with and without the ending.
            for path in [stem(&path), &path] {
                let known = names.exact.entry(file_name(path).to_string()).or_default();
                if !known.iter().any(|(other, _)| *other == index) {
                    known.push((index, path.to_string()));
                }
            }
            let titles = [entry.fields.get(&Field::Title), game.guesses.get(&Field::Title)];
            for title in titles.into_iter().flatten() {
                let known = names.titles.entry(title_key(title)).or_default();
                if known.last().is_none_or(|(last, _)| *last != index) {
                    known.push((index, String::new()));
                }
            }
        }
        names
    }

    fn exact(&self, picture: &Picture) -> Option<(usize, Fit)> {
        let found = self.of_console(self.exact.get(file_name(&picture.stem))?, picture);
        let depth = |path: &str| {
            let rest = picture.stem.strip_suffix(path)?;
            rest.ends_with('/').then(|| path.split('/').count())
        };
        // `Sea/Flight.png` is the picture of `Sea/Flight` and not of `Flight`.
        let deepest = found.iter().filter_map(|(_, path)| depth(path)).max();
        let best: Vec<usize> = found
            .iter()
            .filter(|(_, path)| depth(path) == deepest)
            .map(|(game, _)| *game)
            .collect();
        match best[..] {
            [game] => Some((game, Fit { chosen: picture.chosen, depth: deepest.unwrap_or(0) })),
            _ => None,
        }
    }

    fn similar(&self, picture: &Picture) -> Option<usize> {
        let name = picture.file.path.file_name()?.to_string_lossy();
        let key = title_key(&names::parse(&name, false).title);
        let games = self.titles.get(&key).filter(|_| !key.is_empty())?;
        match self.of_console(games, picture)[..] {
            [(game, _)] => Some(*game),
            _ => None,
        }
    }

    /// The games that remain when a folder above the picture names a console.
    fn of_console<'b>(
        &self,
        games: &'b [(usize, String)],
        picture: &Picture,
    ) -> Vec<&'b (usize, String)> {
        let console = picture.stem.rsplit('/').skip(1).find(|f| self.any_console.contains(*f));
        let fits = |(game, _): &&(usize, String)| {
            let names = &self.consoles[self.games[*game].group];
            console.is_none_or(|folder| names.iter().any(|name| name == folder))
        };
        games.iter().filter(fits).collect()
    }
}
