use engine::Result;
use engine::catalog::releases::{Release, Role};
use engine::export::report::Report;
use engine::export::{self, Scope};
use engine::import::{self, Choices, Goal, ImportPlan, Lists, Source};
use engine::progress::Progress;
use engine::reference::Reference;
use engine::vault::Vault;
use formats::detect::detect;
use formats::model::{Fields, MediaType};
use formats::rules::{self, Target};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::{TempDir, tempdir};

pub fn new_vault() -> (TempDir, Vault) {
    let dir = tempdir().unwrap();
    let mut vault = Vault::create(&dir.path().join("vault")).unwrap();
    vault.bin = fixtures::bin;
    (dir, vault)
}

/// Recognises and reads a folder. `media` is a separate folder with artwork.
pub fn read(chosen: &Path, media: Option<&Path>) -> Source {
    let request = import::Request {
        chosen: chosen.into(),
        found: detect(chosen).remove(0),
        media: media.map(Path::to_path_buf),
    };
    let reference = Reference::none();
    Source::read(request, Lists { reference: &reference, arcade: &[] }, &()).unwrap()
}

/// Like `read`, with the suggestion as the answer to every folder that the source names and
/// that isn't on this computer.
pub fn read_answering(chosen: &Path) -> Source {
    let mut found = detect(chosen).remove(0);
    while let Err(formats::read::ReadError::FolderMissing { configured, suggestion, .. }) =
        formats::read::read(&found)
    {
        assert!(!found.moved.contains_key(&configured), "{configured} is asked again");
        found.moved.insert(configured, suggestion.expect("a suggestion"));
    }
    let request = import::Request { chosen: chosen.into(), found, media: None };
    let reference = Reference::none();
    Source::read(request, Lists { reference: &reference, arcade: &[] }, &()).unwrap()
}

pub fn plan_import(vault: &Vault, source: &Source, choices: &Choices) -> ImportPlan {
    let compared = import::compare(source, vault, &()).unwrap();
    let goal = Goal { vault: Some(vault.root()), compared: Some(&compared), ..Goal::default() };
    import::plan(source, choices, &goal).unwrap()
}

pub fn import(vault: &Vault, source: &Source) -> import::Report {
    import_with(vault, source, &Choices::default())
}

pub fn import_with(vault: &Vault, source: &Source, choices: &Choices) -> import::Report {
    let id = import::begin(vault, source, choices).unwrap();
    let report = import::run(vault, source, choices, &Reference::none(), id, &()).unwrap();
    assert_eq!(report.failed, []);
    report
}

/// Every console of the vault, to a folder that the device sees as `/storage/1A2B-3C4D`.
pub fn request(vault: &Vault, target: &str, root: &Path) -> export::Request {
    let mut systems: Vec<String> = games(vault).into_iter().map(|game| game.system).collect();
    systems.sort();
    systems.dedup();
    let target = rules::get(target).unwrap();
    export::Request {
        target: target.id.clone(),
        root: root.into(),
        root_on_device: Some(root_on_device(target).into()),
        // Only targets that start the games themselves read it.
        launch_command: Some("/usr/bin/retroarch -L {core} {file}".into()),
        scope: Scope { systems, ..Scope::default() },
        ..export::Request::default()
    }
}

fn root_on_device(target: &Target) -> &'static str {
    match target.id.as_str() {
        "retroarch-windows" => r"D:\Games",
        "lakka" => "/storage",
        id if id.ends_with("android") => "/storage/1A2B-3C4D",
        _ => "/home/ada",
    }
}

pub fn plan_export(vault: &Vault, request: &export::Request) -> export::Plan {
    let plan = export::plan::plan(vault, request.clone(), &()).unwrap();
    assert_eq!(plan.blockers, [], "{}", request.target);
    plan
}

pub fn write(vault: &Vault, plan: export::Plan, progress: &dyn Progress) -> Result<Report> {
    let operation = export::journal::begin(vault, &plan)?;
    export::write::run(vault, plan, operation, progress)
}

pub fn export(vault: &Vault, request: &export::Request) -> Report {
    let report = write(vault, plan_export(vault, request), &()).unwrap();
    assert_eq!(report.failed, [], "{}", request.target);
    let folders: Vec<&Path> =
        request.folders.values().chain([&request.root]).map(PathBuf::as_path).collect();
    let named = [&folders[..], &[vault.root()]].concat();
    folders.iter().for_each(|folder| assert_no_path_of_this_computer(folder, &named));
    report
}

/// What an export writes is for the device. A folder of the computer that wrote it breaks there,
/// and tells others who made the card.
fn assert_no_path_of_this_computer(folder: &Path, roots: &[&Path]) {
    let home = std::env::home_dir().unwrap();
    let mut places: Vec<PathBuf> =
        roots.iter().map(|root| fs::canonicalize(root).unwrap()).collect();
    places.extend(roots.iter().map(|root| root.to_path_buf()).chain([home.clone()]));
    let user = home.file_name().unwrap_or_default().to_string_lossy();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            assert_no_path_of_this_computer(&path, roots);
            continue;
        }
        let bytes = fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        let found = places.iter().find(|place| text.contains(place.to_str().unwrap()));
        assert_eq!(found, None, "{}", path.display());
        let mut words = text.split(|c: char| !c.is_alphanumeric());
        assert!(!words.any(|word| word == user), "{} names the person", path.display());
    }
}

pub fn games(vault: &Vault) -> Vec<Release> {
    vault.catalog.releases(&vault.catalog.all_releases().unwrap()).unwrap()
}

pub fn game(vault: &Vault, title: &str) -> Release {
    let all = games(vault);
    let titles: Vec<&str> = all.iter().map(Release::title).collect();
    let found = all.iter().find(|game| game.title() == title);
    found.unwrap_or_else(|| panic!("no {title:?} among {titles:?}")).clone()
}

pub fn shown(game: &Release) -> Fields {
    let shown =
        game.fields.iter().filter_map(|(field, value)| Some((*field, value.shown()?.into())));
    shown.collect()
}

pub type Colour = [u8; 3];

/// The colour in the middle of a picture. Every picture of a test has its own, so it is known
/// again after it was made smaller.
pub fn colour(path: &Path) -> Colour {
    let bytes = fs::read(path).unwrap();
    let picture = image::load_from_memory(&bytes).unwrap().to_rgb8();
    picture.get_pixel(picture.width() / 2, picture.height() / 2).0
}

/// What the pictures of a game show, the main one of each kind first.
pub fn pictures(vault: &Vault, game: &Release) -> BTreeMap<MediaType, Vec<Colour>> {
    let mut found: BTreeMap<MediaType, Vec<Colour>> = BTreeMap::new();
    for media in &game.media {
        if !matches!(media.kind, MediaType::Video | MediaType::Manual) {
            let path = vault.resolve(&media.file.path).unwrap();
            found.entry(media.kind).or_default().push(colour(&path));
        }
    }
    found
}

/// The bytes of a game without its playlists and cue sheets, whose names may change.
pub fn content(game: &Release) -> Vec<String> {
    let parts = game.parts.iter().filter(|p| !matches!(p.role, Role::Playlist | Role::Descriptor));
    let mut all: Vec<String> = parts.map(|p| p.file.clone().unwrap().sha256.unwrap()).collect();
    all.sort();
    all
}
