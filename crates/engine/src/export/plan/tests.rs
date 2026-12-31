use super::*;
use crate::catalog::files::FileKind;
use crate::catalog::matches::Match;
use crate::catalog::releases::{NewRelease, Role};
use crate::catalog::system::{SystemGroup, SystemUse};
use crate::export::Scope;
use crate::export::testing::{file, one_file, paths, planned, replace, single, whole};
use crate::testing::{game, listed_file, media, part, put, vault, voyage};
use fixtures::Snapshot;
use formats::model::MediaType;
use std::fs;

fn system_file(vault: &Vault, system: &str, name: &str) {
    let id = put(vault, FileKind::Bios, &format!("bios/{system}/{name}"), name.as_bytes());
    let use_ = SystemUse {
        system: system.into(),
        emulator: String::new(),
        group: SystemGroup::Bios,
        name: name.into(),
    };
    vault.catalog.add_system_use(id, &use_).unwrap();
}

fn card(dir: &tempfile::TempDir) -> std::path::PathBuf {
    let card = dir.path().join("card");
    fs::create_dir_all(&card).unwrap();
    card
}

#[test]
fn export_plan_a_two_disc_game_brings_its_files_one_cover_and_the_system_file() {
    let (dir, vault) = vault();
    let id = voyage(&vault);
    single(&vault, "psx", "Another", "chd");
    system_file(&vault, "psx", "scph5501.bin");
    system_file(&vault, "saturn", "mpr-17933.bin");
    let mut request = whole("onion", &card(&dir), &[]);
    request.scope.added = vec![id];
    let plan = planned(&vault, &request);
    let mut found = paths(&plan);
    found.sort();
    assert_eq!(
        found,
        [
            "BIOS/scph5501.bin",
            "Roms/PS/.multi-disc/Voyage/D1/Day audio.bin",
            "Roms/PS/.multi-disc/Voyage/D1/Day data.bin",
            "Roms/PS/.multi-disc/Voyage/D1/Day.cue",
            "Roms/PS/.multi-disc/Voyage/D2/Night.bin",
            "Roms/PS/.multi-disc/Voyage/D2/Night.cue",
            "Roms/PS/Imgs/Voyage.png",
            "Roms/PS/Voyage.m3u",
            "Roms/PS/miyoogamelist.xml",
        ]
    );
    assert_eq!(plan.count(State::New), 9);
    assert_eq!(plan.blockers, []);
}

#[test]
fn export_plan_takes_whole_consoles_and_single_games_of_others() {
    let (dir, vault) = vault();
    let gba = ["Orbit", "Paper Kite", "Tin Moon"].map(|title| single(&vault, "gba", title, "gba"));
    let nes = ["Hollow Lane", "Salt"].map(|title| single(&vault, "nes", title, "nes"));
    single(&vault, "snes", "Not Chosen", "sfc");
    let mut request = whole("onion", &card(&dir), &["gba"]);
    request.scope.added = vec![nes[1]];
    request.scope.removed = vec![gba[1]];
    let plan = planned(&vault, &request);
    let titles: Vec<&str> = plan.games.iter().map(|game| game.title.as_str()).collect();
    assert_eq!(titles, ["Orbit", "Tin Moon", "Salt"]);
    assert_eq!(paths(&plan), ["Roms/GBA/Orbit.gba", "Roms/GBA/Tin Moon.gba", "Roms/FC/Salt.nes"]);
}

#[test]
fn export_plan_has_a_file_of_two_games_once() {
    let (dir, vault) = vault();
    let shared = put(&vault, FileKind::Rom, "roms/scummvm/data.pak", b"both games read this");
    for title in ["Fern One", "Fern Two"] {
        let own =
            put(&vault, FileKind::Rom, &format!("roms/scummvm/{title}.svm"), title.as_bytes());
        let parts = vec![
            part(&format!("{title}.svm"), own, Role::Entry),
            part("data.pak", shared, Role::Sidecar),
        ];
        vault.catalog.add_release(&NewRelease { parts, ..game("scummvm", title) }).unwrap();
    }
    let plan = planned(&vault, &whole("onion", &card(&dir), &["scummvm"]));
    let pak = plan.files.iter().filter(|file| file.path.ends_with("data.pak")).count();
    assert_eq!((pak, plan.included().count()), (1, 2));
}

#[test]
fn export_plan_writes_nothing() {
    let (dir, vault) = vault();
    voyage(&vault);
    let card = card(&dir);
    fixtures::write(&card, "Roms/PS/Imgs/Voyage.png", b"someone's");
    let media = vault.root().join("media");
    let roms = vault.root().join("roms");
    let look = || [&media, &roms, &card].map(|folder| Snapshot::take(folder));
    let cache = vault.root().join("cache");
    let cached = cache.exists().then(|| Snapshot::take(&cache));
    let before = look();
    planned(&vault, &whole("onion", &card, &["psx"]));
    for (before, after) in before.iter().zip(look()) {
        assert!(before.diff(&after).is_empty());
    }
    assert!(cached.is_none_or(|cached| cached.diff(&Snapshot::take(&cache)).is_empty()));
    assert_eq!(vault.catalog.operations().unwrap(), []);
}

#[test]
fn export_plan_reports_what_someone_else_put_there() {
    let (dir, vault) = vault();
    let orbit = single(&vault, "gba", "Orbit", "gba");
    single(&vault, "gba", "Kite", "gba");
    let card = card(&dir);
    fixtures::write(&card, "Roms/GBA/orbit.gba", b"another dump");
    fixtures::write(&card, "Roms/GBA/Kite.gba", b"gba Kite");
    let mut request = whole("onion", &card, &["gba"]);
    let plan = planned(&vault, &request);
    let found = file(&plan, "Roms/GBA/Orbit.gba");
    assert_eq!((found.state, &found.reason), (State::Conflicting, &Some(Reason::ChangedThere)));
    assert_eq!(file(&plan, "Roms/GBA/Kite.gba").state, State::Identical);
    assert!(plan.is_up_to_date(), "nobody said yes");
    replace(&vault, &mut request, "Roms/GBA/Orbit.gba");
    assert!(!planned(&vault, &request).is_up_to_date());
    assert_eq!(plan.games[0].release, orbit);
}

#[test]
fn export_plan_leaves_out_games_that_cannot_go_and_says_why() {
    let (dir, vault) = vault();
    let catalog = &vault.catalog;
    let add = |system: &str, title: &str, size: u64, status_missing: bool| {
        let name = format!("{title}.chd");
        let id = listed_file(catalog, FileKind::Rom, &format!("roms/{system}/{name}"), size);
        let mut release =
            NewRelease { parts: vec![part(&name, id, Role::Entry)], ..game(system, title) };
        if status_missing {
            release.parts[0].file = None;
        }
        catalog.add_release(&release).unwrap()
    };
    let large = add("psx", "Too Large", 1 << 32, false);
    let fits = add("psx", "Just Fits", (1 << 32) - 1, false);
    let gone = add("psx", "Gone", 1, true);
    let console = add("ps3", "No Console", 1, false);
    let mut request = whole("onion", &card(&dir), &[]);
    request.scope.added = vec![large, fits, gone, console];
    let plan = planned(&vault, &request);
    let reasons: Vec<_> = plan.games.iter().map(|game| game.excluded.clone()).collect();
    assert_eq!(
        reasons,
        [
            Some(Reason::TooLarge),
            None,
            Some(Reason::MissingFile { name: "Gone.chd".into() }),
            Some(Reason::NoConsole),
        ]
    );
    assert_eq!(paths(&plan), ["Roms/PS/Just Fits.chd"]);
}

#[test]
fn export_plan_never_puts_two_games_under_one_name() {
    let (dir, vault) = vault();
    for system in ["ngp", "ngpc"] {
        single(&vault, system, "Orbit", "ngc");
    }
    let plan = planned(&vault, &whole("anbernic-stock", &card(&dir), &["ngp", "ngpc"]));
    assert_eq!(plan.included().count(), 1);
    let left = plan.games.iter().find_map(|game| game.excluded.clone());
    assert_eq!(left, Some(Reason::NameTaken { by: "Orbit".into() }));
}

#[test]
fn export_plan_names_follow_the_drive_also_in_playlists_and_artwork() {
    let (dir, vault) = vault();
    let list = put(&vault, FileKind::Rom, "roms/psx/Who?/Who?.m3u", b"Who? 1.chd\nWho? 2.chd\n");
    let mut parts = vec![part("Who?.m3u", list, Role::Playlist)];
    for disc in [1, 2] {
        let name = format!("Who? {disc}.chd");
        let id = put(&vault, FileKind::Rom, &format!("roms/psx/Who?/{name}"), name.as_bytes());
        parts.push(crate::catalog::releases::NewPart {
            disc: Some(disc),
            ..part(&name, id, Role::Disc)
        });
    }
    let cover = put(&vault, FileKind::Media, "media/psx/covers/Who?.png", b"cover");
    let release =
        NewRelease { parts, media: vec![media(cover, MediaType::Cover)], ..game("psx", "Who?") };
    vault.catalog.add_release(&release).unwrap();
    let plan = planned(&vault, &whole("onion", &card(&dir), &["psx"]));
    let list = file(&plan, "Roms/PS/Who_.m3u");
    assert_eq!(list.renamed_from.as_deref(), Some("Who?.m3u"));
    assert_eq!(
        list.source,
        Source::Bytes(b".multi-disc/Who_ 1.chd\n.multi-disc/Who_ 2.chd\n".into())
    );
    assert_eq!(file(&plan, "Roms/PS/Imgs/Who_.png").what, What::Media(MediaType::Cover));
}

#[test]
fn export_plan_leaves_out_a_game_whose_own_files_would_get_one_name() {
    let (dir, vault) = vault();
    let mut parts = Vec::new();
    for (name, role) in
        [("Tide.cue", Role::Entry), ("Tide?.bin", Role::Track), ("Tide*.bin", Role::Track)]
    {
        let id = put(&vault, FileKind::Rom, &format!("roms/psx/Tide/{name}"), name.as_bytes());
        parts.push(part(name, id, role));
    }
    vault.catalog.add_release(&NewRelease { parts, ..game("psx", "Tide") }).unwrap();
    let list = put(&vault, FileKind::Rom, "roms/psx/Gone.m3u", b"Gone.chd");
    let parts = vec![part("Gone.m3u", list, Role::Playlist)];
    vault.catalog.add_release(&NewRelease { parts, ..game("psx", "Gone") }).unwrap();
    fs::remove_file(vault.root().join("roms/psx/Gone.m3u")).unwrap();
    let plan = planned(&vault, &whole("onion", &card(&dir), &["psx"]));
    let reasons: Vec<_> = plan.games.iter().filter_map(|game| game.excluded.clone()).collect();
    assert_eq!(
        reasons,
        [Reason::NameTaken { by: "Tide".into() }, Reason::MissingFile { name: "Gone.m3u".into() },]
    );
    assert_eq!(paths(&plan), Vec::<&str>::new());
}

#[test]
fn export_plan_counts_media_apart_and_keeps_what_was_left_out() {
    let (dir, vault) = vault();
    let mut release = one_file(&vault, "gba", "Orbit", "gba");
    for (kind, name) in [(MediaType::Cover, "Orbit.png"), (MediaType::Video, "Orbit.mp4")] {
        let path = format!("media/gba/{}/{name}", kind.folder());
        release.media.push(media(put(&vault, FileKind::Media, &path, &[7; 40_000]), kind));
    }
    vault.catalog.add_release(&release).unwrap();
    let mut request = whole("es-de-linux", &card(&dir), &["gba"]);
    let size = |plan: &Plan, kind| plan.size(|f| f.what == What::Media(kind) && plan.is_written(f));
    let plan = planned(&vault, &request);
    // 32 KiB blocks.
    assert_eq!(size(&plan, MediaType::Video), 65_536);
    request.without = vec![MediaType::Video];
    let plan = planned(&vault, &request);
    assert_eq!((size(&plan, MediaType::Video), size(&plan, MediaType::Cover)), (0, 65_536));
    let video = file(&plan, "ES-DE/downloaded_media/gba/videos/Orbit.mp4");
    assert_eq!((video.state, &video.reason), (State::Excluded, &Some(Reason::LeftOut)));
}

#[test]
fn export_plan_says_when_nothing_is_chosen_or_the_drive_is_full() {
    let (dir, vault) = vault();
    let request = whole("onion", &card(&dir), &["gba"]);
    assert_eq!(planned(&vault, &request).blockers, [Blocker::NothingChosen]);
    single(&vault, "gba", "Orbit", "gba");
    let mut look = crate::export::testing::look(&request, "msdos");
    look.drives[0].space.free = 10_000;
    let plan = build(&vault, request, look, &()).unwrap();
    let space = Blocker::Space { missing: (32 << 10) - 10_000, folder: None };
    assert_eq!(space.text(), "You need 23 KB more space at the destination.");
    assert_eq!(plan.blockers, [space]);
}

#[test]
fn export_plan_asks_for_the_path_on_the_device_only_where_lists_need_it() {
    let (dir, vault) = vault();
    single(&vault, "gba", "Orbit", "gba");
    let mut request = whole("retroarch-android", &card(&dir), &["gba"]);
    let plan = planned(&vault, &request);
    assert!(matches!(plan.blockers[..], [Blocker::DeviceRoot { .. }]), "{:?}", plan.blockers);
    request.root_on_device = Some("/storage/1A2B-3C4D".into());
    assert_eq!(planned(&vault, &request).blockers, []);
}

#[test]
fn export_plan_brings_the_bios_sets_of_a_single_arcade_game_without_listing_them() {
    let (dir, vault) = vault();
    let id = single(&vault, "neogeo", "orbitk", "zip");
    single(&vault, "neogeo", "notme", "zip");
    let mut bios = one_file(&vault, "neogeo", "neogeo", "zip");
    bios.kind = crate::catalog::releases::ReleaseKind::Needed;
    vault.catalog.add_release(&bios).unwrap();
    let mut request = whole("onion", &card(&dir), &[]);
    request.scope = Scope { added: vec![id], ..Scope::default() };
    let plan = planned(&vault, &request);
    assert_eq!(paths(&plan), ["Roms/NEOGEO/orbitk.zip", "Roms/NEOGEO/neogeo.zip"]);
    assert_eq!(plan.included().count(), 1);
}

#[test]
fn export_plan_and_the_quick_total_agree_about_an_empty_card() {
    let (dir, vault) = vault();
    let mut releases = Vec::new();
    for (title, size) in [("Orbit", 10_000), ("Kite", 300)] {
        let mut release = one_file(&vault, "gba", title, "gba");
        for (kind, name) in [(MediaType::Cover, "png"), (MediaType::Video, "mp4")] {
            let path = format!("media/gba/{}/{title}.{name}", kind.folder());
            release.media.push(media(put(&vault, FileKind::Media, &path, &vec![1; size]), kind));
        }
        releases.push(vault.catalog.add_release(&release).unwrap());
    }
    // A target without a folder for this console leaves its games out.
    single(&vault, "wiiu", "Tide", "wux");
    let total = |request: &Request| total(&vault.catalog, request).unwrap();
    let mut request = whole("onion", &card(&dir), &["gba", "wiiu"]);
    for (target, without) in
        [("onion", vec![]), ("es-de-linux", vec![]), ("es-de-linux", vec![MediaType::Video])]
    {
        request.target = target.into();
        request.without = without;
        let plan = plan(&vault, request.clone(), &()).unwrap();
        let copied = plan
            .size(|file| matches!(file.what, What::Game | What::Media(_)) && plan.is_written(file));
        assert_eq!(total(&request), (plan.included().count() as u64, copied), "{target}");
    }
    let all = total(&request);
    request.scope.removed = releases;
    assert_eq!((all.0 - total(&request).0, total(&whole("onion", &card(&dir), &[])).0), (2, 0));
}

/// A game with a cover, for Steam ROM Manager.
fn with_cover(vault: &Vault, system: &str, title: &str, file: &str) {
    let kind = if system == "gba" { "gba" } else { "sfc" };
    let mut release = one_file(vault, system, file, kind);
    release.details = game(system, title).details;
    let path = format!("media/{system}/covers/{file}.png");
    release
        .media
        .push(media(put(vault, FileKind::Media, &path, file.as_bytes()), MediaType::Cover));
    vault.catalog.add_release(&release).unwrap();
}

fn steam(card: &std::path::Path, systems: &[&str]) -> Request {
    let mut request = whole("steam-rom-manager", card, systems);
    request.root_on_device = Some("/home/deck".into());
    request.launch_command = Some("/usr/bin/retroarch -L {core} {file}".into());
    request
}

#[test]
fn export_plan_for_steam_names_the_pictures_after_titles_of_their_own() {
    let (dir, vault) = vault();
    with_cover(&vault, "snes", "Star Otter", "Otter USA");
    with_cover(&vault, "gba", "Star Otter", "Otter");
    let plan = planned(&vault, &steam(&card(&dir), &["snes", "gba"]));
    assert_eq!(plan.blockers, []);
    let pictures = plan.files.iter().filter(|file| matches!(file.what, What::Media(_)));
    let pictures: Vec<&str> = pictures.map(|file| file.path.as_str()).collect();
    assert_eq!(
        pictures,
        [
            "Emulation/steam-rom-manager/tall/Star Otter (GBA).png",
            "Emulation/steam-rom-manager/tall/Star Otter (SNES).png",
        ]
    );
    let list = file(&plan, "Emulation/steam-rom-manager/manifests/retro-vault-sync.json");
    let Source::Bytes(bytes) = &list.source else { panic!("a list is made of bytes") };
    let titles: Vec<String> = formats::steam_srm::read(bytes)
        .unwrap()
        .iter()
        .map(|item| item["title"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(titles, ["Star Otter (GBA)", "Star Otter (SNES)"]);
    let notes: Vec<&str> = plan.notes.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(
        notes,
        [
            "Another game has or had the same title, so Steam shows Star Otter (GBA).",
            "Another game has or had the same title, so Steam shows Star Otter (SNES).",
        ]
    );
}

#[test]
fn export_plan_for_steam_keeps_the_titles_in_its_list() {
    let (dir, vault) = vault();
    with_cover(&vault, "snes", "Star Otter", "Otter USA");
    with_cover(&vault, "gba", "Star Otter", "Otter");
    let card = card(&dir);
    // An earlier export had only the game for the SNES.
    let file = "/home/deck/Emulation/roms/snes/Otter USA.sfc";
    let list = serde_json::json!([{"title": "Star Otter", "romFile": file}]).to_string();
    fixtures::write(
        &card,
        "Emulation/steam-rom-manager/manifests/retro-vault-sync.json",
        list.as_bytes(),
    );
    let plan = planned(&vault, &steam(&card, &["snes", "gba"]));
    let pictures = plan.files.iter().filter(|file| matches!(file.what, What::Media(_)));
    let pictures: Vec<&str> = pictures.map(|file| file.path.as_str()).collect();
    assert_eq!(
        pictures,
        [
            "Emulation/steam-rom-manager/tall/Star Otter (GBA).png",
            "Emulation/steam-rom-manager/tall/Star Otter.png",
        ]
    );
}

#[test]
fn export_plan_for_steam_asks_for_a_command_unless_emudeck_starts_the_games() {
    let (dir, vault) = vault();
    single(&vault, "snes", "Otter", "sfc");
    let card = card(&dir);
    let mut request = steam(&card, &["snes"]);
    request.launch_command = None;
    let example = "/usr/bin/retroarch -L {core} {file}";
    let asks = |why| [Blocker::LaunchCommand { example, why }];
    assert_eq!(planned(&vault, &request).blockers, asks(None));
    // The question comes back and says why.
    request.launch_command = Some(r#"/usr/bin/x "--rom={file}""#.into());
    let blockers = planned(&vault, &request).blockers;
    assert!(matches!(blockers[..], [Blocker::LaunchCommand { why: Some(_), .. }]), "{blockers:?}");
    request.launch_command = None;
    fixtures::write(&card, "Emulation/tools/launchers/retroarch.sh", b"#!/bin/sh\n");
    assert_eq!(planned(&vault, &request).blockers, []);
}

#[test]
fn export_plan_says_when_there_are_more_games_than_the_launcher_handles_well() {
    let (dir, vault) = vault();
    for title in ["Otter", "Lamp", "Moss"] {
        single(&vault, "snes", title, "sfc");
    }
    let request = steam(&card(&dir), &["snes"]);
    let notice = |most| {
        let mut look = crate::export::testing::look(&request, "msdos");
        look.target.to_mut().most_games = Some(most);
        let plan = build(&vault, request.clone(), look, &()).unwrap();
        plan.notices.iter().find(|notice| matches!(notice, Notice::ManyGames { .. })).cloned()
    };
    assert_eq!(notice(3), None);
    let many = notice(2).unwrap();
    assert_eq!(
        many.text(),
        "You chose 3 games. This launcher gets slow with more than 2, so choose your favourites \
         or a few consoles."
    );
}

#[test]
fn export_plan_never_reaches_into_steams_own_folder() {
    let (dir, vault) = vault();
    single(&vault, "snes", "Otter", "sfc");
    let steam_folder = dir.path().join("Steam");
    fixtures::write(&steam_folder, "config/loginusers.vdf", b"\"users\"\n{\n}\n");
    let grid = steam_folder.join("userdata/1/config/grid");
    fs::create_dir_all(&grid).unwrap();
    let link = dir.path().join("link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&grid, &link).unwrap();
    #[cfg(not(unix))]
    fs::create_dir_all(&link).unwrap();
    let before = Snapshot::take(&steam_folder);
    let mut inside = vec![steam_folder.clone(), grid];
    inside.extend(cfg!(unix).then_some(link));
    for root in inside {
        match plan(&vault, steam(&root, &["snes"]), &()) {
            Err(Error::Refused(text)) => assert!(text.contains("another program"), "{text}"),
            other => panic!("{} was planned: {:?}", root.display(), other.map(|plan| plan.files)),
        }
    }
    // Beside it, nothing that is planned lies in it.
    let plan = plan(&vault, steam(&card(&dir), &["snes"]), &()).unwrap();
    assert!(!plan.files.is_empty());
    for file in &plan.files {
        let real = plan.places.join(&file.path);
        assert!(!real.starts_with(&steam_folder), "{}", real.display());
    }
    assert!(before.diff(&Snapshot::take(&steam_folder)).is_empty());
}

#[test]
fn games_get_the_names_of_the_game_database_only_when_the_person_wants_them() {
    let (dir, vault) = vault();
    let recognised = |title: &str, algo: &str, entry: &str| {
        let id = single(&vault, "gba", title, "gba");
        let found = Match {
            database: "invented".into(),
            list: "Nintendo - Game Boy Advance".into(),
            version: "1".into(),
            entry: entry.into(),
            algo: algo.into(),
            verified: true,
        };
        vault.catalog.set_match(id, &found).unwrap();
    };
    recognised("orbit", "sha1", "Orbit (USA)");
    // The match rests on the file name, so it says nothing new.
    recognised("comet", "name", "Comet (Europe)");
    // Two copies of one game can't have the same name.
    recognised("voyage", "sha1", "Voyage (USA)");
    recognised("voyage copy", "sha1", "Voyage (USA)");
    // Another game has the name already.
    recognised("lander", "sha1", "Moon Lander");
    single(&vault, "gba", "Moon Lander", "gba");

    let own = ["Moon Lander", "comet", "lander", "orbit", "voyage copy", "voyage"];
    let better = ["Moon Lander", "Orbit (USA)", "comet", "lander", "voyage copy", "voyage"];
    // RESET Collection finds no artwork by itself.
    for (target, wanted, names) in
        [("retroframe", false, own), ("retroframe", true, better), ("reset-collection", true, own)]
    {
        let request = Request { database_names: wanted, ..whole(target, &card(&dir), &["gba"]) };
        let plan = planned(&vault, &request);
        let mut found = paths(&plan);
        found.sort();
        assert_eq!(found, names.map(|name| format!("ROMs/gba/{name}.gba")), "{target}");
        let renamed = plan.files.iter().filter_map(|file| file.renamed_from.as_deref());
        let expected: &[&str] = if names == better { &["orbit.gba"] } else { &[] };
        assert_eq!(renamed.collect::<Vec<_>>(), expected);
    }
}
