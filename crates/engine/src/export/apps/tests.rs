use super::*;
use crate::catalog::files::{FileKind, Status};
use crate::catalog::operations::OperationState;
use crate::export::destinations::remember_export;
use crate::export::journal::begin;
use crate::export::manifest::Manifest;
use crate::export::plan::{self, build};
use crate::export::testing::{look, one_file, whole};
use crate::export::update::requests;
use crate::export::write::resume;
use crate::export::{Gone, Reason};
use crate::file_names::FileSystem;
use crate::progress::Progress;
use crate::testing::{media, put, vault, voyage};
use fixtures::{Snapshot, png};
use formats::model::MediaType;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use tempfile::TempDir;

const ES_DE: &str = "es-de-linux";
const RETROARCH: &str = "retroarch-linux";
const KITE: &str = "ROMs/gba/Kite.gba";
const ORBIT: &str = "ROMs/gba/Orbit.gba";
const KITE_COVER: &str = "ES-DE/downloaded_media/gba/covers/Kite.png";
const GAMELIST: &str = "ES-DE/gamelists/gba/gamelist.xml";
const PLAYLIST: &str = ".config/retroarch/playlists/Nintendo - Game Boy Advance.lpl";
const THUMBNAIL: &str =
    ".config/retroarch/thumbnails/Nintendo - Game Boy Advance/Named_Boxarts/Kite.png";

/// The test library: two games of the Game Boy Advance with covers, and a game on two discs.
struct Card {
    /// Goes before the folder, because Windows removes no vault that is open.
    vault: Vault,
    _dir: TempDir,
    card: PathBuf,
    kite: i64,
    voyage: i64,
}

fn card() -> Card {
    let (dir, vault) = vault();
    let [_, kite] = ["Orbit", "Kite"].map(|title| add(&vault, title));
    let voyage = voyage(&vault);
    // A cover that is a picture.
    let cover =
        put(&vault, FileKind::Media, "media/psx/covers/Voyage (3).png", &png(30, 40, [9; 3]));
    let cover = vault.catalog.add_media(voyage, &media(cover, MediaType::Cover)).unwrap();
    vault.catalog.choose_main_media(cover, MediaType::Cover).unwrap();
    let card = dir.path().join("card");
    fs::create_dir(&card).unwrap();
    Card { vault, _dir: dir, card, kite, voyage }
}

fn add(vault: &Vault, title: &str) -> i64 {
    let mut release = one_file(vault, "gba", title, "gba");
    let cover = format!("media/gba/covers/{title}.png");
    let cover = put(vault, FileKind::Media, &cover, &png(30, 40, [title.len() as u8, 2, 3]));
    release.media = vec![media(cover, MediaType::Cover)];
    vault.catalog.add_release(&release).unwrap()
}

impl Card {
    /// What an app gets: the Game Boy Advance and the PlayStation, with the root as the device
    /// names it for the playlists.
    fn request(&self, app: &str) -> Request {
        let request = whole(app, &self.card, &["gba", "psx"]);
        Request { root_on_device: Some("/home/ada".into()), ..request }
    }

    fn plan(&self, requests: Vec<Request>) -> Together {
        let looks = requests.into_iter().map(|request| {
            let look = look(&request, "msdos");
            (request, look)
        });
        plan_looked(&self.vault, looks.collect(), &()).unwrap()
    }

    fn both(&self) -> Together {
        self.plan(vec![self.request(ES_DE), self.request(RETROARCH)])
    }

    fn has(&self, path: &str) -> bool {
        self.card.join(path).exists()
    }

    fn text(&self, path: &str) -> String {
        fs::read_to_string(self.card.join(path)).unwrap()
    }

    /// The apps that the card's record says need the file at this path.
    fn apps(&self, path: &str) -> String {
        let record = Manifest::load(&self.card, &[]).unwrap();
        let text = || self.text(".retro-vault-sync/manifest.tsv");
        record.newest(path).unwrap_or_else(|| panic!("{path} isn't in {}", text())).apps.clone()
    }

    /// Remembers the destination of ES-DE's export, and adds RetroArch to it.
    fn remembered(&self) -> i64 {
        let plan = self.plan(vec![self.request(ES_DE)]).plans.remove(0);
        let operation = begin(&self.vault, &plan).unwrap();
        run(&self.vault, plan, operation, &()).unwrap();
        let destination = remember_export(&self.vault, operation, "Handheld").unwrap();
        let mut apps = self.vault.catalog.destination(destination).unwrap().apps;
        apps.push(Request { target: RETROARCH.into(), ..apps[0].clone() });
        self.vault.catalog.set_apps(destination, &apps).unwrap();
        destination
    }

    fn update(&self, destination: i64, remove: &[i64], remove_apps: &[&str]) -> Together {
        let mut requests = requests(&self.vault, destination).unwrap();
        for request in &mut requests {
            let update = request.update.as_mut().unwrap();
            update.remove = remove.to_vec();
            update.remove_apps = remove_apps.iter().map(|app| app.to_string()).collect();
        }
        self.plan(requests)
    }
}

impl Card {
    /// Says in the record that only these apps need the file at this path.
    fn set_apps(&self, path: &str, apps: &str) {
        let record = self.card.join(".retro-vault-sync/manifest.tsv");
        let text = fs::read_to_string(&record).unwrap();
        let lines = text.lines().map(|line| {
            let mut cells: Vec<&str> = line.split('\t').collect();
            if cells.last() == Some(&path) {
                cells[5] = apps;
            }
            cells.join("\t") + "\n"
        });
        fs::write(&record, lines.collect::<String>()).unwrap();
    }

    /// Leaves `game` out of the destination's choice.
    fn leave_out(&self, destination: i64, game: i64) {
        let mut choice = self.vault.catalog.destination(destination).unwrap().choice;
        choice.removed.push(game);
        self.vault.catalog.set_choice(destination, &choice).unwrap();
    }

    /// Takes `app` away from the destination.
    fn without(&self, destination: i64, app: &str) {
        let mut apps = self.vault.catalog.destination(destination).unwrap().apps;
        apps.retain(|one| one.target != app);
        self.vault.catalog.set_apps(destination, &apps).unwrap();
    }
}

/// Ends the program when the export starts to write this file.
struct KillAt(&'static str);

impl Progress for KillAt {
    fn report(&self, _: &str, _: u64, _: u64, current: &str) {
        if current == self.0 {
            panic!("killed");
        }
    }
}

/// Stops the export at its `n`th look whether to go on.
struct Stop {
    at: u32,
    looks: AtomicU32,
}

impl Progress for Stop {
    fn cancelled(&self) -> bool {
        self.looks.fetch_add(1, Ordering::Relaxed) == self.at
    }
}

fn game_files(plan: &Plan) -> Vec<(&str, State)> {
    let files = plan.files.iter().filter(|file| file.what == What::Game);
    files.map(|file| (file.path.as_str(), file.state)).collect()
}

/// What each plan would write.
fn written_now(together: &Together) -> Vec<Vec<(&str, State, &Option<Reason>)>> {
    let plans = together.plans.iter().map(|plan| {
        let files = plan.files.iter().filter(|file| plan.is_written(file));
        files.map(|file| (file.path.as_str(), file.state, &file.reason)).collect()
    });
    plans.collect()
}

fn titles(plan: &Plan) -> Vec<&str> {
    let mut titles: Vec<&str> = plan.included().map(|game| game.title.as_str()).collect();
    titles.sort();
    titles
}

#[test]
fn several_apps_share_every_game_file_and_both_show_the_test_library() {
    let card = card();
    let together = card.both();
    let [es_de, retroarch] = &together.plans[..] else { panic!("two plans") };
    let roms: Vec<String> = game_files(es_de).into_iter().map(|(path, _)| path.into()).collect();
    assert!(roms.contains(&KITE.into()) && roms.contains(&ORBIT.into()), "{roms:?}");
    // RetroArch takes every one of them as it is, and writes none.
    let shared: Vec<(&str, State)> = roms.iter().map(|path| (&**path, State::Identical)).collect();
    assert_eq!(game_files(retroarch), shared);
    assert!(es_de.blockers.is_empty() && retroarch.blockers.is_empty(), "{:?}", retroarch.blockers);
    assert_eq!(titles(es_de), ["Kite", "Orbit", "Voyage & Tide"]);
    assert_eq!(titles(retroarch), titles(es_de));

    let reports = write(&card.vault, together, &()).unwrap();
    let written = |report: &Report| report.files_written;
    assert!(written(&reports[1]) < written(&reports[0]), "{reports:?}");
    assert_eq!((reports[0].games, reports[1].games), (3, 3));
    for path in &roms {
        assert_eq!(card.apps(path), format!("{ES_DE} {RETROARCH}"), "{path}");
    }
    assert_eq!(card.apps(GAMELIST), ES_DE);
    assert_eq!(card.apps(PLAYLIST), RETROARCH);
    assert!(card.text(GAMELIST).contains("./Kite.gba"), "{}", card.text(GAMELIST));
    let playlist = card.text(PLAYLIST);
    assert!(playlist.contains("/home/ada/ROMs/gba/Kite.gba"), "{playlist}");
    assert!(playlist.contains("/home/ada/ROMs/gba/Orbit.gba"), "{playlist}");
    // RetroArch starts ES-DE's copy of the game on two discs.
    let playlist = card.text(".config/retroarch/playlists/Sony - PlayStation.lpl");
    assert!(playlist.contains("/home/ada/ROMs/psx/Sea/Voyage.m3u/Voyage.m3u"), "{playlist}");

    // Nothing is left to do for either.
    let again = card.both();
    assert!(again.plans.iter().all(Plan::is_up_to_date), "{:?}", written_now(&again));
}

#[test]
fn several_apps_write_a_shared_file_again_when_the_app_before_could_not() {
    let card = card();
    let mut together = card.both();
    // ES-DE leaves Kite out after the review.
    let at = together.plans[0].files.iter().position(|file| file.path == KITE).unwrap();
    together.plans[0].files[at].state = State::Excluded;
    write(&card.vault, together, &()).unwrap();
    assert!(card.has(KITE));
    // ES-DE's list names it as well.
    assert!(card.text(GAMELIST).contains("./Kite.gba") && card.text(PLAYLIST).contains("Kite.gba"));
    assert_eq!(card.apps(KITE), format!("{ES_DE} {RETROARCH}"));
    assert!(card.both().plans.iter().all(Plan::is_up_to_date));
}

#[test]
fn several_apps_leave_out_a_game_whose_name_an_app_before_needs_otherwise() {
    let card = card();
    // Batocera keeps its games in `roms`, which is ES-DE's `ROMs` on a FAT32 card. A game on two
    // discs is a folder there for ES-DE, where Batocera needs its playlist.
    let together = card.plan(vec![card.request(ES_DE), card.request("batocera")]);
    let batocera = &together.plans[1];
    let voyage = batocera.games.iter().find(|game| game.release == card.voyage).unwrap();
    assert_eq!(voyage.excluded, Some(Reason::NameTaken { by: "ES-DE on Linux".into() }));
    assert_eq!(titles(batocera), ["Kite", "Orbit"]);
    let shared =
        [("roms/gba/Kite.gba", State::Identical), ("roms/gba/Orbit.gba", State::Identical)];
    let mut files = game_files(batocera);
    files.sort();
    assert_eq!(files, shared);
    assert!(batocera.blockers.is_empty(), "{:?}", batocera.blockers);
    assert_eq!(titles(&together.plans[0]), ["Kite", "Orbit", "Voyage & Tide"]);
}

#[test]
fn several_apps_tell_names_apart_as_the_app_that_ignores_case_does() {
    let card = card();
    let plan = card.plan(vec![card.request(ES_DE)]).plans.remove(0);
    // A card that tells capitals apart, for an app on Android that doesn't.
    let rules = vec![FileSystem::Ext4, FileSystem::Android];
    let mut others = OtherApps { rules, drives: vec![FileSystem::Ext4], ..OtherApps::default() };
    others.add(&plan, |_| true);
    let made_from = &plan.files.iter().find(|file| file.path == KITE).unwrap().made_from;
    let name = Some("ES-DE on Linux");
    assert_eq!(others.holder(&plan.places, KITE, made_from), None);
    // Another file, another spelling, a file where it is a folder, and a folder where it is a file.
    assert_eq!(others.holder(&plan.places, KITE, "other bytes"), name);
    assert_eq!(others.holder(&plan.places, "ROMs/gba/KITE.gba", made_from), name);
    assert_eq!(others.holder(&plan.places, "ROMs/GBA", made_from), name);
    assert_eq!(others.holder(&plan.places, "ROMs/gba/Kite.gba/1.gba", made_from), name);
    assert_eq!(others.holder(&plan.places, "ROMs/gba/Comet.gba", made_from), None);
}

#[test]
fn several_apps_stop_before_two_apps_write_other_lists_at_one_path() {
    let card = card();
    // ES-DE on Windows names the same lists, and here one game has another emulator in it.
    let mut windows = card.request("es-de-windows");
    windows.emulators.games.insert(card.kite, "mGBA (Standalone)".into());
    let together = card.plan(vec![card.request(ES_DE), windows]);
    let blockers = &together.plans[1].blockers;
    let [Blocker::OtherFolder { text }] = &blockers[..] else { panic!("{blockers:?}") };
    assert!(text.contains("ES-DE on Linux and ES-DE on Windows"), "{text}");
    let before = Snapshot::take(&card.card);
    assert!(matches!(write(&card.vault, together, &()), Err(crate::Error::Refused(_))));
    assert!(before.diff(&Snapshot::take(&card.card)).is_empty());
}

#[test]
fn several_apps_never_take_another_apps_file_as_their_own() {
    let card = card();
    let es_de = card.request(ES_DE);
    write(&card.vault, card.plan(vec![es_de.clone()]), &()).unwrap();
    // ES-DE's copy of Kite has other bytes, as for a file that the vault has in another version.
    let record = card.card.join(".retro-vault-sync/manifest.tsv");
    let line = |text: &str| {
        text.lines().find(|line| line.ends_with(&format!("\t{KITE}"))).unwrap().to_string()
    };
    let text = fs::read_to_string(&record).unwrap();
    let old = line(&text);
    let bytes = b"another version";
    fs::write(card.card.join(KITE), bytes).unwrap();
    let mut cells: Vec<String> = old.split('\t').map(String::from).collect();
    (cells[0], cells[1], cells[2], cells[3]) =
        (crate::hash::sha256_of(bytes), bytes.len().to_string(), "0".into(), "another".into());
    fs::write(&record, text.replace(&old, &cells.join("\t"))).unwrap();

    let alone = card.plan(vec![card.request(RETROARCH)]).plans.remove(0);
    let kite = alone.files.iter().find(|file| file.path == KITE).unwrap();
    let by = Reason::NameTaken { by: "ES-DE on Linux".into() };
    assert_eq!((kite.state, kite.reason.as_ref()), (State::Conflicting, Some(&by)));
    write(&card.vault, Together { plans: vec![alone], shared: vec![Vec::new()] }, &()).unwrap();
    assert_eq!(fs::read(card.card.join(KITE)).unwrap(), bytes);
    // ES-DE itself takes it back.
    let es_de = card.plan(vec![es_de]).plans.remove(0);
    assert_eq!(es_de.files.iter().find(|file| file.path == KITE).unwrap().state, State::Updated);
}

#[test]
fn several_apps_update_a_remembered_destination_with_one_review() {
    let card = card();
    let destination = card.remembered();
    let together = card.update(destination, &[], &[]);
    assert_eq!(together.plans.len(), 2);
    assert!(together.plans[1].files.iter().any(|file| file.path == PLAYLIST));
    write(&card.vault, together, &()).unwrap();
    assert!(card.has(PLAYLIST) && card.has(THUMBNAIL));
    assert_eq!(card.apps(KITE), format!("{ES_DE} {RETROARCH}"));
    assert!(card.update(destination, &[], &[]).plans.iter().all(Plan::is_up_to_date));
    // One app alone, as when its update goes on after a stop, leaves the other's files.
    let mut one = requests(&card.vault, destination).unwrap().remove(0);
    one.update.as_mut().unwrap().remove = vec![card.kite];
    let alone = build(&card.vault, one.clone(), look(&one, "msdos"), &()).unwrap();
    assert!(alone.gone.is_empty() && alone.gone_apps.is_empty(), "{:?}", alone.gone);
}

#[test]
fn several_apps_remove_a_file_only_once_no_app_needs_it() {
    let card = card();
    let destination = card.remembered();
    write(&card.vault, card.update(destination, &[], &[]), &()).unwrap();
    let mut choice = card.vault.catalog.destination(destination).unwrap().choice;
    choice.removed.push(card.kite);
    card.vault.catalog.set_choice(destination, &choice).unwrap();

    // RetroArch's playlist would still show Kite, so none of its files can go.
    let together = card.update(destination, &[card.kite], &[]);
    let gone: Vec<&Gone> = together.plans.iter().flat_map(|plan| &plan.gone).collect();
    assert_eq!(gone.len(), 1, "{gone:?}");
    assert!(!gone[0].remove && gone[0].files.contains(&KITE.to_string()), "{gone:?}");
    assert!(together.plans[0].notices.contains(&Notice::StayListed { games: 1 }));
    assert!(together.plans.iter().all(|plan| plan.removed().is_empty()));
    write(&card.vault, together, &()).unwrap();
    assert!(card.has(KITE) && card.has(KITE_COVER) && card.has(THUMBNAIL));
}

#[test]
fn several_apps_removing_retroarch_keeps_every_game_that_es_de_uses() {
    let card = card();
    let destination = card.remembered();
    write(&card.vault, card.update(destination, &[], &[]), &()).unwrap();
    let mut apps = card.vault.catalog.destination(destination).unwrap().apps;
    apps.retain(|app| app.target == ES_DE);
    card.vault.catalog.set_apps(destination, &apps).unwrap();
    let es_de_files = |plan: &Plan| {
        let files = plan.files.iter().filter(|file| file.state != State::Excluded);
        files.map(|file| file.path.clone()).collect::<Vec<_>>()
    };

    // Without a yes RetroArch's files stay.
    let together = card.update(destination, &[], &[]);
    let plan = &together.plans[0];
    let [gone] = &plan.gone_apps[..] else { panic!("{:?}", plan.gone_apps) };
    assert_eq!((&*gone.app, gone.remove), (RETROARCH, false));
    assert!(gone.files.contains(&PLAYLIST.into()) && gone.files.contains(&THUMBNAIL.into()));
    assert!(es_de_files(plan).iter().all(|path| !gone.files.contains(path)), "{gone:?}");
    assert!(plan.gone.is_empty() && plan.is_up_to_date(), "{:?}", plan.gone);
    let kept = es_de_files(plan);
    write(&card.vault, together, &()).unwrap();
    assert!(card.has(PLAYLIST));

    let together = card.update(destination, &[], &[RETROARCH]);
    let reports = write(&card.vault, together, &()).unwrap();
    assert!(!card.has(PLAYLIST) && !card.has(THUMBNAIL));
    assert!(kept.iter().all(|path| card.has(path)), "{kept:?}");
    assert_eq!(reports[0].games, 3);
    assert!(card.text(GAMELIST).contains("./Kite.gba") && card.has(KITE) && card.has(ORBIT));
    let plan = card.update(destination, &[], &[RETROARCH]).plans.remove(0);
    assert!(plan.gone_apps.is_empty() && plan.is_up_to_date());
}

#[test]
fn several_apps_note_an_app_before_it_writes_so_a_stop_never_lets_its_games_go() {
    let card = card();
    let destination = card.remembered();
    // RetroArch's first update ends after its first playlist, long before the end of its run.
    let kill = KillAt(".config/retroarch/playlists/Sony - PlayStation.lpl");
    let together = card.update(destination, &[], &[]);
    let killed = catch_unwind(AssertUnwindSafe(|| write(&card.vault, together, &kill)));
    assert!(killed.is_err());
    assert!(card.text(PLAYLIST).contains("Kite.gba"));
    assert_eq!(card.apps(KITE), format!("{ES_DE} {RETROARCH}"));

    // So Kite stays when it is no longer chosen, as RetroArch shows it in its menu.
    card.leave_out(destination, card.kite);
    let together = card.update(destination, &[card.kite], &[]);
    assert!(together.plans.iter().all(|plan| plan.removed().is_empty()));
    write(&card.vault, together, &()).unwrap();
    assert!(card.has(KITE) && card.text(PLAYLIST).contains("Kite.gba"));
}

#[test]
fn several_apps_note_an_app_that_a_record_lost_even_when_nothing_else_changes() {
    let card = card();
    write(&card.vault, card.both(), &()).unwrap();
    card.set_apps(KITE, ES_DE);
    let together = card.both();
    assert!(together.plans[0].is_up_to_date());
    assert!(!together.plans[1].is_up_to_date(), "{:?}", written_now(&together));
    write(&card.vault, together, &()).unwrap();
    assert_eq!(card.apps(KITE), format!("{ES_DE} {RETROARCH}"));
    assert!(card.both().plans.iter().all(Plan::is_up_to_date));
}

#[test]
fn several_apps_leave_a_file_of_an_older_record_to_any_app() {
    let card = card();
    let destination = card.remembered();
    // The record as v1.1 wrote it, which doesn't say which apps need a file.
    let record = card.card.join(".retro-vault-sync/manifest.tsv");
    let text = fs::read_to_string(&record).unwrap();
    let (header, lines) = text.split_once('\n').unwrap();
    let header = header.replace("manifest 3", "manifest 2");
    let lines = lines.lines().map(|line| {
        let mut cells: Vec<&str> = line.splitn(7, '\t').collect();
        cells.remove(5);
        cells.join("\t") + "\n"
    });
    fs::write(&record, format!("{header}\n{}", lines.collect::<String>())).unwrap();

    let together = card.update(destination, &[], &[]);
    assert!(together.plans[0].is_up_to_date(), "{:?}", written_now(&together));
    write(&card.vault, together, &()).unwrap();
    assert!(card.text(".retro-vault-sync/manifest.tsv").starts_with("retro-vault-sync manifest 3"));
    // ES-DE wrote it, and nothing says that only RetroArch needs it.
    assert_eq!(card.apps(KITE), "");
    assert_eq!(card.apps(PLAYLIST), RETROARCH);
    assert!(card.update(destination, &[], &[]).plans.iter().all(Plan::is_up_to_date));

    // Without RetroArch, a yes takes only RetroArch's own files.
    card.without(destination, RETROARCH);
    write(&card.vault, card.update(destination, &[], &[RETROARCH]), &()).unwrap();
    assert!(!card.has(PLAYLIST) && card.has(KITE) && card.has(GAMELIST));
}

#[test]
fn several_apps_keep_the_last_copy_of_a_chosen_game_that_no_app_takes_now() {
    let card = card();
    let destination = card.remembered();
    write(&card.vault, card.update(destination, &[], &[]), &()).unwrap();
    // As an earlier version left it, when ES-DE couldn't write Kite and RetroArch did.
    card.set_apps(KITE, RETROARCH);
    // And now Kite's file is missing in the vault.
    let release = card.vault.catalog.releases(&[card.kite]).unwrap().remove(0);
    let file = release.parts[0].file.as_ref().unwrap().id;
    card.vault.catalog.set_status(&[file], Status::Missing).unwrap();
    card.without(destination, RETROARCH);
    let together = card.update(destination, &[], &[RETROARCH]);
    let plan = &together.plans[0];
    let kite = plan.games.iter().find(|game| game.release == card.kite).unwrap();
    assert!(kite.excluded.is_some(), "{kite:?}");
    assert!(!plan.removed().contains(KITE), "{:?}", plan.gone_apps);
    write(&card.vault, together, &()).unwrap();
    assert!(card.has(KITE) && !card.has(PLAYLIST));
}

#[test]
fn several_apps_removing_an_app_leaves_its_settings_and_the_lists_with_edits() {
    let card = card();
    let destination = card.remembered();
    write(&card.vault, card.update(destination, &[], &[]), &()).unwrap();
    // ES-DE's settings, which the app changed once after a yes.
    let settings = "ES-DE/settings/es_settings.xml";
    let bytes = b"<string name=\"CollectionSystemsCustom\" value=\"Favourites\" />";
    fixtures::write(&card.card, settings, bytes);
    let sha = crate::hash::sha256_of(bytes);
    let line = format!("{sha}\t{}\t0\t{sha}\t\t{ES_DE}\t{settings}\n", bytes.len());
    let record = card.card.join(".retro-vault-sync/manifest.tsv");
    fs::write(&record, card.text(".retro-vault-sync/manifest.tsv") + &line).unwrap();

    card.without(destination, ES_DE);
    let together = card.update(destination, &[], &[ES_DE]);
    let plan = &together.plans[0];
    let [gone] = &plan.gone_apps[..] else { panic!("{:?}", plan.gone_apps) };
    assert!(gone.files.contains(&KITE_COVER.into()), "{gone:?}");
    let kept = [GAMELIST.to_string(), settings.into()];
    assert!(kept.iter().all(|path| gone.kept.contains(path) && !gone.files.contains(path)));
    let notice = Notice::AppGone { app: "ES-DE on Linux".into(), kept: gone.kept.len() };
    assert!(plan.notices.contains(&notice), "{:?}", plan.notices);
    assert!(notice.text().contains("aren't offered"), "{}", notice.text());
    write(&card.vault, together, &()).unwrap();
    assert!(!card.has(KITE_COVER) && card.has(GAMELIST) && card.has(settings));
    assert!(card.has(KITE) && card.has(ORBIT) && card.has(THUMBNAIL));
}

#[test]
fn several_apps_share_the_room_on_a_drive() {
    let card = card();
    let roomy = card.both();
    let need: Vec<u64> = roomy.plans.iter().map(|plan| plan::needed(plan, |_| true)).collect();
    assert!(need.iter().all(|need| *need > 0), "{need:?}");
    // Enough for either app alone, not for both.
    let free = need[0].max(need[1]);
    let looks = [card.request(ES_DE), card.request(RETROARCH)].map(|request| {
        let mut look = look(&request, "msdos");
        look.drives.iter_mut().for_each(|on| on.space.free = free);
        (request, look)
    });
    let together = plan_looked(&card.vault, looks.into(), &()).unwrap();
    let blockers: Vec<&Blocker> = together.plans.iter().flat_map(|plan| &plan.blockers).collect();
    let missing = need[0] + need[1] - free;
    assert_eq!(blockers, [&Blocker::Space { missing, folder: None }]);
}

#[test]
fn several_apps_that_stop_anywhere_end_with_every_file_of_both() {
    let mut finished = false;
    for at in 0..200 {
        let card = card();
        let stop = Stop { at, looks: AtomicU32::new(0) };
        let stopped = write(&card.vault, card.both(), &stop).is_err();
        let was_told = stop.looks.load(Ordering::Relaxed) > at;
        assert!(!stopped || was_told, "the export failed before step {at}");
        let operations = card.vault.catalog.operations().unwrap();
        // Each app's export is in Activity from the start, and none stays running.
        assert_eq!(operations.len(), 2, "step {at}");
        let is_running =
            |one: &crate::catalog::operations::Operation| one.state == OperationState::Running;
        assert!(!operations.iter().any(is_running), "step {at}");
        // Once RetroArch's run started, the record names it for the files that it shares.
        if stopped && operations[1].state == OperationState::Done {
            assert_eq!(card.apps(KITE), format!("{ES_DE} {RETROARCH}"), "step {at}");
        }
        write(&card.vault, card.both(), &()).unwrap();
        for path in [KITE, ORBIT] {
            assert_eq!(card.apps(path), format!("{ES_DE} {RETROARCH}"), "step {at}");
        }
        assert!(card.text(GAMELIST).contains("./Kite.gba"), "step {at}");
        assert!(card.text(PLAYLIST).contains("Kite.gba"), "step {at}");
        assert!(card.both().plans.iter().all(Plan::is_up_to_date), "step {at}");
        if !stopped {
            finished = true;
            break;
        }
    }
    assert!(finished);
}

#[test]
fn several_apps_stopped_in_the_first_app_go_on_each_by_itself() {
    let card = card();
    let destination = card.remembered();
    add(&card.vault, "Lantern");
    let stop = Stop { at: 0, looks: AtomicU32::new(0) };
    assert!(write(&card.vault, card.update(destination, &[], &[]), &stop).is_err());
    // Both exports of the update are in Activity, stopped.
    let operations = card.vault.catalog.operations().unwrap();
    let [retroarch, es_de, ..] = &operations[..] else { panic!("{operations:?}") };
    assert_eq!(
        (es_de.product.as_str(), retroarch.product.as_str()),
        ("ES-DE on Linux", "RetroArch on Linux")
    );
    let states = [es_de.state, retroarch.state];
    assert_eq!(states, [OperationState::Interrupted; 2]);
    assert!(!card.has(PLAYLIST));

    // Alone before ES-DE, RetroArch would write its own copy of a game on several discs.
    let before = Snapshot::take(&card.card);
    let refused = resume(&card.vault, retroarch.id, &());
    let Err(Error::Refused(why)) = refused else { panic!("{:?}", refused.map(|r| r.games)) };
    assert!(why.contains("ES-DE on Linux"), "{why}");
    assert!(before.diff(&Snapshot::take(&card.card)).is_empty());
    resume(&card.vault, es_de.id, &()).unwrap();
    resume(&card.vault, retroarch.id, &()).unwrap();
    assert!(card.has(PLAYLIST) && card.text(PLAYLIST).contains("Lantern.gba"));
    assert!(card.text(GAMELIST).contains("Lantern.gba"));
    // Alone, RetroArch can't take ES-DE's copy of a game on several discs: the next update does,
    // and the destination waits for it.
    let voyage = || {
        let playlist = ".config/retroarch/playlists/Sony - PlayStation.lpl";
        card.has(playlist) && card.text(playlist).contains("Voyage")
    };
    assert!(!voyage());
    assert_eq!(card.vault.catalog.waiting(destination).unwrap().added, 1);
    write(&card.vault, card.update(destination, &[], &[]), &()).unwrap();
    assert!(voyage());
    assert_eq!(card.vault.catalog.destinations_waiting().unwrap(), 0);
    let again = card.update(destination, &[], &[]);
    assert!(again.plans.iter().all(Plan::is_up_to_date), "{:?}", written_now(&again));
}

#[test]
fn several_apps_removing_retroarch_leaves_a_playlist_that_held_the_persons_own_item() {
    let card = card();
    let destination = card.remembered();
    // The person's own homebrew game was in RetroArch's playlist before the app came.
    let homebrew = r#"{"version": "1.5", "items": [{"path": "/home/ada/homebrew/Dot.gba",
        "label": "Dot", "core_path": "DETECT", "core_name": "DETECT", "crc32": "DETECT",
        "db_name": "Nintendo - Game Boy Advance.lpl"}]}"#;
    fixtures::write(&card.card, PLAYLIST, homebrew.as_bytes());
    write(&card.vault, card.update(destination, &[], &[]), &()).unwrap();
    let playlist = card.text(PLAYLIST);
    assert!(playlist.contains("Dot.gba") && playlist.contains("Kite.gba"), "{playlist}");
    assert!(card.has(&format!(".retro-vault-sync/kept/original/{PLAYLIST}")));

    card.without(destination, RETROARCH);
    let together = card.update(destination, &[], &[RETROARCH]);
    let [gone] = &together.plans[0].gone_apps[..] else { panic!("{:?}", together.plans[0]) };
    assert!(gone.kept.contains(&PLAYLIST.into()) && !gone.files.contains(&PLAYLIST.into()));
    write(&card.vault, together, &()).unwrap();
    assert!(card.text(PLAYLIST).contains("Dot.gba") && !card.has(THUMBNAIL));
}
