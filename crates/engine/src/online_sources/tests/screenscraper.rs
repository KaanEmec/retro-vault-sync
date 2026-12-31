//! ScreenScraper against a pretend server with its stored invented answers. The real one is
//! never asked.

use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::files::{FileHash, FileKind};
use crate::catalog::questions::Proposal;
use crate::catalog::questions::QuestionState;
use crate::catalog::releases::{Release, Role};
use crate::hash::RAW;
use crate::import::Overwrite;
use crate::online_sources::screenscraper::{
    self, Found, NAME_MATCH, Run, ScreenScraper, next_midnight_in_paris as next_midnight,
};
use fixtures::screenscraper::{GAME, SYSTEMS};
use formats::model::MediaType;
use tempfile::TempDir;

/// ScreenScraper as a build with an invented developer login has it.
const BUILT: Site = Site {
    developer: &[("devid", Some("dev-41")), ("devpassword", Some("dev-word-9c1e"))],
    ..SCREENSCRAPER
};

/// The developer logins that tests invent. No other value is written for one in the repository.
const INVENTED: [&str; 2] = ["dev-41", "dev-word-9c1e"];

const SHA1: &str = "5c1f0a6e2b9d4c7a8e3f1b0d9c6a5e4f3b2a1c0d";

/// `200 OK` with a body.
fn ok(body: impl Into<Vec<u8>>) -> (&'static str, &'static str, Vec<u8>) {
    ("200 OK", "", body.into())
}

fn status(line: &'static str) -> (&'static str, &'static str, Vec<u8>) {
    (line, "", b"Erreur".to_vec())
}

/// A vault with Orbit (USA).sfc of the Super Nintendo, with its checksums, waiting for
/// ScreenScraper, and the person's agreement and login.
fn orbit() -> (TempDir, Vault, Online, i64) {
    let (dir, vault) = testing::vault();
    let rom = testing::put(&vault, FileKind::Rom, "roms/snes/Orbit (USA).sfc", &[7; 4096]);
    let mut new = testing::game("snes", "Orbit");
    new.details.values.insert(Field::Region, "USA".into());
    new.parts = vec![testing::part("Orbit (USA).sfc", rom, Role::Entry)];
    let id = vault.catalog.add_release(&new).unwrap();
    let hash = |algo: &str, value: &str| FileHash {
        scope: RAW.into(),
        algo: algo.into(),
        value: value.into(),
        size: Some(4096),
    };
    let hashes = [
        hash("crc32", "1a2b3c4d"),
        hash("md5", "0f1e2d3c4b5a69788796a5b4c3d2e1f0"),
        hash("sha1", SHA1),
    ];
    vault.catalog.set_hashes(rom, &hashes).unwrap();
    vault.catalog.queue_lookups(SCREENSCRAPER.id, &[id]).unwrap();
    let keys = FakeKeys::default();
    let online = online(dir.path(), &keys);
    online.answer(&BUILT, true).unwrap();
    online.set_key(&BUILT, "ssid", "otter").unwrap();
    online.set_key(&BUILT, "sspassword", TEST_KEY).unwrap();
    (dir, vault, online, id)
}

fn run(vault: &Vault, online: &Online, site: &Pretend) -> Result<Run> {
    let rules = Overwrite::default();
    let screenscraper =
        ScreenScraper { vault, online, site: &BUILT, base: &site.url, rules: &rules };
    screenscraper.run(&())
}

fn release(vault: &Vault, id: i64) -> Release {
    vault.catalog.releases(&[id]).unwrap().remove(0)
}

/// The main file of a kind, with its region.
fn main_media(game: &Release, kind: MediaType) -> Option<(String, Option<String>)> {
    let main = game.media.iter().find(|media| media.kind == kind && media.is_main)?;
    Some((main.file.path.clone(), main.region.clone()))
}

fn png(colour: u8) -> Vec<u8> {
    fixtures::png(8, 8, [colour, 2, 3])
}

#[test]
fn screenscraper_brings_details_and_artwork_by_checksum_and_keeps_edits_and_chosen_pictures() {
    let (dir, vault, online, id) = orbit();
    let catalog = &vault.catalog;
    catalog.edit(&[id], Field::Publisher, &Edit::Set("Mine".into())).unwrap();
    let own = testing::put(&vault, FileKind::Media, "media/snes/screenshots/mine.png", &png(9));
    catalog.add_own_media(id, &testing::media(own, MediaType::Screenshot)).unwrap();
    let site = serve(vec![
        ok(SYSTEMS),
        ok(GAME),
        ok(png(1)),
        // No screenshot is asked for: the person chose one.
        ok(png(2)),
        ok("NOMEDIA"),
        ok(b"%PDF-1.4 invented manual".to_vec()),
    ]);

    let run = run(&vault, &online, &site).unwrap();
    assert_eq!(run.found, [(id, Found::Checksum)]);
    assert_eq!(run.outcome, Outcome::default());
    assert!(!run.unknown_consoles.is_empty());
    assert!(run.unknown_consoles.iter().all(|(system, _)| *system != "snes"));
    assert!(catalog.queued_lookups(SCREENSCRAPER.id).unwrap().is_empty());

    let requests = site.requests();
    assert_eq!(requests.len(), 6, "{requests:#?}");
    let asked = &requests[1];
    assert!(asked.starts_with("GET /jeuInfos.php?"), "{asked}");
    for sent in
        ["crc=1a2b3c4d", "md5=0f1e", &format!("sha1={SHA1}"), "romtaille=4096", "systemeid=4"]
    {
        assert!(asked.contains(sent), "{sent}: {asked}");
    }
    assert!(!asked.contains("romnom"), "the first request is by checksum only: {asked}");
    let media: Vec<&str> = requests[2..].iter().map(|r| r.split(' ').nth(1).unwrap()).collect();
    assert!(media[0].starts_with("/mediaJeu.php?") && media[0].contains("media=box-2D(us)"));
    assert!(media[1].contains("jeuid=90001") && media[1].contains("media=wheel-hd(eu)"));
    assert!(media[3].starts_with("/mediaManuelJeu.php?"), "{media:?}");

    let game = release(&vault, id);
    let source = catalog.sources().unwrap().into_iter().find(|s| s.product == "screenscraper");
    let source = source.unwrap().id;
    assert_eq!(game.shown(Field::Title), Some("Orbit: Lost Signal"));
    assert_eq!(game.fields[&Field::Title].source, Some(source));
    assert_eq!(game.shown(Field::Developer), Some("Homebrew Collective"));
    assert_eq!(game.shown(Field::Rating), Some("0.8"));
    assert_eq!(game.fields[&Field::Rating].raw.as_deref(), Some("16"));
    assert_eq!(game.shown(Field::Publisher), Some("Mine"));
    let cover = main_media(&game, MediaType::Cover).unwrap();
    assert_eq!(cover, ("media/snes/covers/Orbit (USA).png".into(), Some("USA".into())));
    assert_eq!(main_media(&game, MediaType::Logo).unwrap().1, Some("Europe".into()));
    assert!(main_media(&game, MediaType::Manual).unwrap().0.ends_with("Orbit (USA).pdf"));
    assert_eq!(
        main_media(&game, MediaType::Screenshot).unwrap().0,
        "media/snes/screenshots/mine.png"
    );
    assert!(main_media(&game, MediaType::Fanart).is_none());

    // What came keeps the site, its id of the game, the date and the licence, and no key.
    let (kept_by, record) = catalog.records(id).unwrap().remove(0);
    assert_eq!(kept_by, source);
    let provided = &record.provided[&Field::Title];
    assert_eq!((provided.by.as_str(), provided.id.as_deref()), ("screenscraper", Some("90001")));
    assert!(provided.licence.as_deref().unwrap().starts_with("CC BY-NC-SA 4.0"));
    assert_eq!(record.media.len(), 3);
    assert!(record.media.iter().all(|media| media.provided.as_ref() == Some(provided)));
    for file in walk(dir.path()) {
        let bytes = fs::read(&file).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains(TEST_KEY) && !text.contains("dev-word-9c1e"), "{file:?}");
    }
    // The person's own limits set the pace.
    assert_eq!(online.state(&BUILT).unwrap().per_minute, Some(240));
}

#[test]
fn screenscraper_puts_a_match_by_name_in_questions_and_not_in_the_games_details() {
    let (_dir, vault, id, site) = matched_by_name();
    let catalog = &vault.catalog;
    let requests = site.requests();
    assert!(requests[1].contains(&format!("sha1={SHA1}")) && !requests[1].contains("romnom"));
    let by_name = &requests[2];
    assert!(by_name.contains("romnom=Orbit") && by_name.contains("romtaille=4096"), "{by_name}");
    assert!(!by_name.contains("crc=") && !by_name.contains("sha1="), "{by_name}");
    assert!(catalog.is_miss(SCREENSCRAPER.id, &format!("sha1:{SHA1}")).unwrap());

    // Nothing of it is in the game: not the title of that edition, nor a picture.
    let game = release(&vault, id);
    assert_eq!(game.shown(Field::Title), Some("Orbit"));
    assert_eq!(game.shown(Field::Description), None);
    assert_eq!(game.shown(Field::Developer), None);
    assert!(game.media.is_empty());
    assert!(catalog.records(id).unwrap().is_empty());
    let questions = catalog.questions(QuestionState::Open).unwrap();
    assert!(questions.iter().all(|q| q.group == NAME_MATCH && q.release == Some(id)));
    let about: Vec<String> = questions.iter().map(|q| about(&q.proposal)).collect();
    assert_eq!(about, ["description", "cover", "screenshot", "logo"]);

    // Only the person's yes brings it.
    let description = questions.iter().find(|q| matches!(q.proposal, Proposal::Field { .. }));
    catalog.answer(&[description.unwrap().id], QuestionState::Accepted).unwrap();
    let game = release(&vault, id);
    assert!(game.shown(Field::Description).unwrap().starts_with("A lost ship"));
    assert_eq!(game.shown(Field::Title), Some("Orbit"));
}

#[test]
fn screenscraper_stores_a_picture_of_a_name_match_only_on_yes_and_nothing_of_a_rejected_one() {
    let (_dir, vault, id, _site) = matched_by_name();
    let catalog = &vault.catalog;
    // The pictures wait in the cache, outside the catalog, until the person answers.
    assert_eq!(catalog.file_count().unwrap(), 1, "only the game");
    assert!(walk(&vault.root().join("media")).is_empty());
    assert_eq!(waiting(&vault).len(), 3);
    let questions = catalog.questions(QuestionState::Open).unwrap();
    let asked = |kind: &str| questions.iter().find(|q| about(&q.proposal) == kind).unwrap().id;
    let (cover, screenshot, logo) = (asked("cover"), asked("screenshot"), asked("logo"));

    screenscraper::answer(&vault, &[cover], QuestionState::Rejected, &()).unwrap();
    assert_eq!(waiting(&vault).len(), 2);
    assert_eq!(catalog.file_count().unwrap(), 1);
    assert!(release(&vault, id).media.is_empty());
    assert!(walk(&vault.root().join("media")).is_empty());

    // An ignored one can still be answered, so its picture waits.
    screenscraper::answer(&vault, &[logo], QuestionState::Ignored, &()).unwrap();
    screenscraper::answer(&vault, &[screenshot], QuestionState::Accepted, &()).unwrap();
    assert_eq!(waiting(&vault).len(), 1);
    let game = release(&vault, id);
    let shot = main_media(&game, MediaType::Screenshot).unwrap();
    assert_eq!(shot.0, "media/snes/screenshots/Orbit (USA).png");
    assert_eq!(game.media.len(), 1);
    assert_eq!(catalog.file_count().unwrap(), 2);

    // A question that goes away takes its picture along.
    vault.catalog.answer(&[logo], QuestionState::Rejected).unwrap();
    screenscraper::forget_waiting(&vault).unwrap();
    assert!(waiting(&vault).is_empty());
}

/// Orbit, found by ScreenScraper only by its file name, with three pictures for questions.
fn matched_by_name() -> (TempDir, Vault, i64, Pretend) {
    let (dir, vault, online, id) = orbit();
    let site = serve(vec![
        ok(SYSTEMS),
        status("404 Not Found"),
        ok(GAME),
        ok(png(1)),
        ok(png(2)),
        ok(png(3)),
        ok("NOMEDIA"),
        ok("NOMEDIA"),
    ]);
    let run = run(&vault, &online, &site).unwrap();
    assert_eq!(run.found, [(id, Found::Name)]);
    (dir, vault, id, site)
}

/// What a question is about: a detail or a kind of media.
fn about(proposal: &Proposal) -> String {
    match proposal {
        Proposal::Field { field, .. } => field.to_string(),
        Proposal::Media(media) => media.kind.to_string(),
        Proposal::Fetched { kind, .. } => kind.to_string(),
    }
}

/// The pictures that wait in the vault's cache.
fn waiting(vault: &Vault) -> Vec<PathBuf> {
    let folder = vault.root().join("cache/online");
    if folder.exists() { walk(&folder) } else { Vec::new() }
}

#[test]
fn screenscraper_remembers_what_it_did_not_find_by_checksum_and_by_name() {
    let (_dir, vault, online, id) = orbit();
    let site = serve(vec![ok(SYSTEMS), status("404 Not Found"), status("404 Not Found")]);
    assert_eq!(run(&vault, &online, &site).unwrap().found, [(id, Found::Nothing)]);
    let name = "name:4:Orbit (USA).sfc";
    assert!(vault.catalog.is_miss(SCREENSCRAPER.id, name).unwrap());

    vault.catalog.queue_lookups(SCREENSCRAPER.id, &[id]).unwrap();
    let again = serve(vec![ok(SYSTEMS)]);
    assert_eq!(run(&vault, &online, &again).unwrap().found, [(id, Found::Nothing)]);
    assert_eq!(again.requests().len(), 1, "only the list of consoles");
}

#[test]
fn screenscraper_stops_until_midnight_in_paris_when_the_days_limit_is_reached() {
    for refusal in ["430 Quota", "431 Unknown"] {
        let (dir, vault, online, id) = orbit();
        let site = serve(vec![ok(SYSTEMS), status(refusal)]);
        let run = run(&vault, &online, &site).unwrap();
        let midnight = next_midnight(now());
        assert_eq!(run.outcome.waits_until, Some(midnight), "{refusal}");
        assert!(run.found.is_empty());
        assert_eq!(vault.catalog.queued_lookups(SCREENSCRAPER.id).unwrap(), [id]);
        // Also after a restart, and without a request.
        let restarted = self::online(dir.path(), &FakeKeys::default());
        assert_eq!(restarted.waits_until(&BUILT).unwrap(), Some(midnight));
        let gone = serve(Vec::new());
        let again = self::run(&vault, &restarted, &gone).unwrap();
        assert_eq!(again.outcome.waits_until, Some(midnight));
    }

    // An answer that says that the day's requests are used up stops the run as well.
    let (_dir, vault, online, id) = orbit();
    let used_up = SYSTEMS.replace("\"119\"", "\"20000\"");
    let site = serve(vec![ok(used_up)]);
    let run = run(&vault, &online, &site).unwrap();
    assert_eq!(run.outcome.waits_until, Some(next_midnight(now())));
    assert_eq!((site.requests().len(), run.found.len()), (1, 0));
    assert_eq!(vault.catalog.queued_lookups(SCREENSCRAPER.id).unwrap(), [id]);
}

#[test]
fn screenscraper_days_end_at_midnight_in_paris() {
    // 2026-12-31T22:59:59Z, 23:00:00Z and 23:30:00Z.
    let next = |now: u64| utc(next_midnight(now) * 1000);
    assert_eq!(next(1_798_757_999), "2026-12-31T23:00:00Z");
    assert_eq!(next(1_798_758_000), "2027-01-01T23:00:00Z");
    assert_eq!(next(1_798_759_800), "2027-01-01T23:00:00Z");
}

#[test]
fn screenscraper_closed_to_non_members_asks_to_sign_in_and_keeps_the_queue() {
    let (_dir, vault, online, id) = orbit();
    let site = serve(vec![ok(SYSTEMS), status("401 Unauthorized")]);
    let Err(Error::Refused(why)) = run(&vault, &online, &site) else { panic!("not refused") };
    assert!(why.contains("members") && why.contains("Sign in"), "{why}");
    assert_eq!(vault.catalog.queued_lookups(SCREENSCRAPER.id).unwrap(), [id]);
}

#[test]
fn screenscraper_leaves_out_a_console_that_its_own_list_does_not_have() {
    let (_dir, vault, online, id) = orbit();
    let site = serve(vec![ok(r#"{"response": {"systemes": [{"id": 1}, {"id": 3}]}}"#)]);
    let run = run(&vault, &online, &site).unwrap();
    assert_eq!(run.found, [(id, Found::NoConsole)]);
    assert!(run.unknown_consoles.contains(&("snes", "4")));
    assert!(!run.unknown_consoles.iter().any(|(system, _)| *system == "nes"));
    assert_eq!(site.requests().len(), 1);
}

#[test]
fn screenscraper_is_off_without_the_developer_login_of_the_build() {
    let (_dir, vault, online, _) = orbit();
    let rules = Overwrite::default();
    let site = serve(Vec::new());
    let unbuilt = Site { developer: &[("devid", None), ("devpassword", None)], ..SCREENSCRAPER };
    let screenscraper = ScreenScraper {
        vault: &vault,
        online: &online,
        site: &unbuilt,
        base: &site.url,
        rules: &rules,
    };
    assert!(matches!(screenscraper.run(&()), Err(Error::Refused(_))));
}

#[test]
fn the_screenscraper_developer_login_is_in_no_file_of_the_repository() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    let mut ignored: Vec<&str> =
        ignore.lines().map(|line| line.trim().trim_end_matches('/')).collect();
    ignored.retain(|line| !line.is_empty() && !line.starts_with('#'));
    ignored.push(".git");
    let files = files_of(&root, &root, &ignored);
    assert!(files.len() > 300, "{} files", files.len());

    // The build's own login, when this test runs with it, by its value: it is never printed.
    let names = ["RVS_SCREENSCRAPER_DEVID", "RVS_SCREENSCRAPER_DEVPASSWORD"];
    let mut real: Vec<String> = names.iter().filter_map(|name| std::env::var(name).ok()).collect();
    real.extend(BUILT_LOGIN.iter().flatten().map(|value| value.to_string()));
    real.retain(|value| !value.trim().is_empty());
    let mut found = Vec::new();
    for file in files {
        let bytes = fs::read(&file).unwrap();
        let has = |value: &String| bytes.windows(value.len()).any(|w| w == value.as_bytes());
        if real.iter().any(has) {
            found.push(file.display().to_string());
        }
        let text = String::from_utf8_lossy(&bytes);
        for (number, line) in text.lines().enumerate() {
            if written_logins(line).iter().any(|value| !INVENTED.contains(value)) {
                found.push(format!("{}:{}", file.display(), number + 1));
            }
        }
    }
    assert!(found.is_empty(), "a developer login is written in {found:#?}");
}

/// The login that this build has.
const BUILT_LOGIN: [Option<&str>; 2] =
    [option_env!("RVS_SCREENSCRAPER_DEVID"), option_env!("RVS_SCREENSCRAPER_DEVPASSWORD")];

/// Every file below `folder`, apart from what git ignores.
fn files_of(root: &Path, folder: &Path, ignored: &[&str]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let below = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        let name = path.file_name().unwrap().to_string_lossy();
        if ignored.iter().any(|pattern| *pattern == below || *pattern == name) {
            continue;
        }
        if path.is_dir() { files.extend(files_of(root, &path, ignored)) } else { files.push(path) }
    }
    files
}

/// The values that a line gives a developer login: in an address or a shell after `=`, in
/// Rust after `", Some("`, and in JSON or TypeScript after `:`. A word that only contains the
/// name, as `includeVideos` does, isn't one. An empty value, a variable and a hidden one are
/// no login.
fn written_logins(line: &str) -> Vec<&str> {
    let mut values = Vec::new();
    for name in ["devid", "devpassword", "DEVID", "DEVPASSWORD"] {
        for (at, _) in line.match_indices(name) {
            let before = line[..at].chars().next_back();
            let after = &line[at + name.len()..];
            if before.is_some_and(|c| c.is_ascii_alphanumeric())
                || after.starts_with(|c: char| c.is_ascii_alphanumeric())
            {
                continue;
            }
            let (value, end): (&str, &[char]) = if let Some(value) = after.strip_prefix('=') {
                (value, &['&', ' ', '"', '\'', ';', '\t'])
            } else if let Some(value) = after.strip_prefix("\", Some(\"") {
                (value, &['"'])
            } else {
                let value = after.trim_start_matches(['"', '\'']).trim_start();
                let Some(value) = value.strip_prefix(':').map(str::trim_start) else { continue };
                let Some(value) = value.strip_prefix(['"', '\'']) else { continue };
                (value, &['"', '\''])
            };
            let value = &value[..value.find(end).unwrap_or(value.len())];
            if !(value.is_empty() || value.starts_with(['$', '{']) || value == "(hidden)") {
                values.push(value);
            }
        }
    }
    values
}

#[test]
fn screenscraper_developer_logins_are_found_however_they_are_written() {
    let lines = [
        (
            "https://api.screenscraper.fr/api2/jeuInfos.php?devid=dev-41&devpassword=dev-word-9c1e",
            2,
        ),
        ("RVS_SCREENSCRAPER_DEVID=dev-41 cargo build", 1),
        ("    (\"devid\", Some(\"dev-41\")),", 1),
        ("{\"devpassword\": \"dev-word-9c1e\"}", 1),
        ("devid: 'dev-41',", 1),
        ("devid=${{ secrets.DEVID }} devpassword=(hidden) devid=&", 0),
        ("(\"devid\", option_env!(\"RVS_SCREENSCRAPER_DEVID\")), (\"devid\", \"app\")", 0),
        ("includeVideos: true, devidentity: 'x'", 0),
    ];
    for (line, logins) in lines {
        assert_eq!(written_logins(line).len(), logins, "{line}");
    }
}
