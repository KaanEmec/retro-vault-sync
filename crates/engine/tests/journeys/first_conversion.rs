//! The worked first conversion: one game on two discs with two covers, once from ES-DE and once
//! from folders somebody made up. Moving, losing and restoring the vault, and the awkward cases.

use crate::support::*;
use engine::backup;
use engine::catalog::edits::Edit;
use engine::catalog::files::Status;
use engine::catalog::questions::QuestionState;
use engine::catalog::releases::{Part, Release, Role};
use engine::catalog::search::{Filter, Sort};
use engine::export::Reason;
use engine::export::report::Loss;
use engine::health::{self, Depth};
use engine::import::plan::GroupChoice;
use engine::import::{self, Choices};
use engine::reference::Reference;
use engine::vault::Vault;
use fixtures::{Snapshot, png, rom, tree};
use formats::model::{Field, MediaType};
use std::fs;
use std::path::Path;
use tempfile::{TempDir, tempdir};

const BLUE: Colour = [30, 90, 160];
const ORANGE: Colour = [200, 120, 40];

const DETAILS: [(Field, &str); 5] = [
    (Field::Title, "Voyage & Tide"),
    (Field::SortTitle, "Voyage"),
    (Field::Rating, "0.8"),
    (Field::ReleaseDate, "1998-10-03"),
    (Field::Favorite, "true"),
];

fn from_es_de() -> (TempDir, Vault) {
    let source = tempdir().unwrap();
    fixtures::layout_a(source.path());
    let before = Snapshot::take(source.path());
    let (dir, vault) = new_vault();
    import(&vault, &read(source.path(), Some(&source.path().join("Alternates"))));
    assert!(before.diff(&Snapshot::take(source.path())).is_empty());
    (dir, vault)
}

/// The person names the console, picks the covers and types the details in.
fn from_own_folders() -> (TempDir, Vault) {
    let folder = tempdir().unwrap();
    fixtures::layout_b(folder.path());
    let before = Snapshot::take(folder.path());
    let (dir, vault) = new_vault();
    let source = read(folder.path(), None);
    let group = &plan_import(&vault, &source, &Choices::default()).groups[0];
    let shelf = GroupChoice { id: group.id.clone(), system: Some("psx".into()), included: true };
    let choices = Choices { groups: vec![shelf], ..Choices::default() };
    let id = import::begin(&vault, &source, &choices).unwrap();
    let report = import::run(&vault, &source, &choices, &Reference::none(), id, &()).unwrap();
    assert_eq!((report.games_added, report.questions), (1, 2));
    let asked = vault.catalog.questions(QuestionState::Open).unwrap();
    let ids: Vec<i64> = asked.iter().map(|question| question.id).collect();
    vault.catalog.answer(&ids, QuestionState::Accepted).unwrap();
    let game = games(&vault).remove(0);
    let details = DETAILS.map(|(field, value)| (field, Edit::Set(value.into())));
    vault.catalog.edit_details(game.id, &details).unwrap();
    let main = |media: &&engine::catalog::releases::Media| {
        colour(&vault.resolve(&media.file.path).unwrap()) == BLUE
    };
    let cover = game.media.iter().find(main).unwrap().id;
    vault.catalog.choose_main_media(cover, MediaType::Cover).unwrap();
    assert!(before.diff(&Snapshot::take(folder.path())).is_empty());
    (dir, vault)
}

fn parts(vault: &Vault, game: &Release) -> Vec<(String, Role, Option<u32>, Vec<u8>)> {
    let part = |part: &Part| {
        let path = vault.resolve(&part.file.as_ref().unwrap().path).unwrap();
        (part.name.clone(), part.role, part.disc, fs::read(path).unwrap())
    };
    game.parts.iter().map(part).collect()
}

#[test]
fn first_conversion_gives_one_catalog_from_es_de_and_from_own_folders() {
    let ((_a, es_de), (_b, own)) = (from_es_de(), from_own_folders());
    for vault in [&es_de, &own] {
        let [game] = &games(vault)[..] else { panic!("one game on two discs") };
        for (field, value) in DETAILS {
            assert_eq!(game.shown(field), Some(value));
        }
        let roles = |role| game.parts.iter().filter(|part| part.role == role).count();
        assert_eq!((roles(Role::Playlist), roles(Role::Descriptor), roles(Role::Track)), (1, 2, 3));
        assert_eq!(pictures(vault, game)[&MediaType::Cover], [BLUE, ORANGE]);
        assert_eq!(vault.catalog.file_count().unwrap(), 8);
    }
    assert_eq!(parts(&es_de, &games(&es_de)[0]), parts(&own, &games(&own)[0]));
    let records = es_de.catalog.records(games(&es_de)[0].id).unwrap();
    assert_eq!(records[0].1.extra, [("x-fixture".to_string(), "keep this field".to_string())]);
}

#[test]
fn first_conversion_vault_moves_as_a_whole_and_finds_everything_again() {
    let (dir, vault) = from_es_de();
    let id = games(&vault)[0].id;
    vault.catalog.edit(&[id], Field::Genre, &Edit::Set("Sailing".into())).unwrap();
    let before =
        (vault.id().to_string(), games(&vault), Snapshot::take(&vault.root().join("roms")));
    drop(vault);
    let elsewhere = tempdir().unwrap();
    let moved = elsewhere.path().join("Another place");
    fs::rename(dir.path().join("vault"), &moved).unwrap();

    let vault = Vault::open(&moved).unwrap();
    vault.catalog.rebuild_search().unwrap();
    assert_eq!((vault.id(), games(&vault)), (&*before.0, before.1));
    assert!(before.2.diff(&Snapshot::take(&moved.join("roms"))).is_empty());
    for text in ["voyage", "tide", "sailing"] {
        let filter = Filter { text: text.into(), ..Filter::default() };
        let page = vault.catalog.list(&filter, Sort::Title, false, 0, 100).unwrap();
        assert_eq!(page.rows.iter().map(|row| row.id).collect::<Vec<_>>(), [id], "{text}");
    }
    let checked = health::check(&vault, Depth::Full, &()).unwrap();
    assert_eq!((checked.files, checked.missing, checked.changed), (8, 0, 0));
}

/// The catalog is lost, and one track with it. The snapshot brings back the edits and links,
/// and nothing invents a game from the tracks that are left.
#[test]
fn first_conversion_vault_comes_back_from_a_snapshot_and_names_the_missing_track() {
    let (dir, vault) = from_es_de();
    let id = games(&vault)[0].id;
    vault.catalog.edit(&[id], Field::Title, &Edit::Set("My Voyage".into())).unwrap();
    let before = games(&vault);
    let snapshot = backup::take(&vault).unwrap();
    let root = dir.path().join("vault");
    let track = before[0].parts.iter().find(|part| part.name.ends_with("Night.bin")).unwrap();
    let track = track.file.clone().unwrap();
    drop(vault);
    fs::remove_file(root.join("library.sqlite")).unwrap();
    fs::remove_file(root.join(&track.path)).unwrap();

    let vault = backup::restore(&root, &snapshot).unwrap();
    assert_eq!(games(&vault), before);
    let checked = health::check(&vault, Depth::Full, &()).unwrap();
    assert_eq!((checked.missing, checked.changed), (1, 0));
    let [game] = &games(&vault)[..] else { panic!("still one game") };
    assert_eq!((game.title(), game.parts.len(), game.media.len()), ("My Voyage", 6, 2));
    let missing = |part: &&Part| part.file.as_ref().unwrap().status == Status::Missing;
    let missing: Vec<_> = game.parts.iter().filter(missing).collect();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].file.as_ref().unwrap().path, track.path);

    let card = tempdir().unwrap();
    let request = request(&vault, "es-de-linux", card.path());
    let plan = engine::export::plan::plan(&vault, request, &()).unwrap();
    let reasons: Vec<_> = plan.games.iter().map(|game| game.excluded.clone()).collect();
    assert_eq!(reasons, [Some(Reason::MissingFile { name: missing[0].name.clone() })]);
}

/// Only the files were kept elsewhere, all but one track, and a snapshot. They make the vault
/// again in a new folder, and the old one stays as it is.
#[test]
fn first_conversion_vault_comes_back_in_a_fresh_folder_without_one_file() {
    let (dir, vault) = from_es_de();
    let id = games(&vault)[0].id;
    vault.catalog.edit(&[id], Field::Title, &Edit::Set("My Voyage".into())).unwrap();
    let before = games(&vault);
    let snapshot = backup::take(&vault).unwrap();
    let is_lost = |part: &&Part| part.name.ends_with("Night.bin");
    let lost = before[0].parts.iter().find(is_lost).unwrap().file.clone().unwrap().path;

    let elsewhere = tempdir().unwrap();
    let fresh = elsewhere.path().join("Restored vault");
    let files = before[0].parts.iter().filter_map(|part| part.file.as_ref());
    for file in files.chain(before[0].media.iter().map(|media| &media.file)) {
        if file.path != lost {
            let bytes = fs::read(vault.root().join(&file.path)).unwrap();
            fixtures::write(&fresh, &file.path, &bytes);
        }
    }
    drop(vault);
    let old = Snapshot::take(dir.path());

    let vault = backup::restore(&fresh, &snapshot).unwrap();
    assert!(old.diff(&Snapshot::take(dir.path())).is_empty());
    assert_eq!((vault.root(), games(&vault)), (fresh.as_path(), before));
    let checked = health::check(&vault, Depth::Full, &()).unwrap();
    assert_eq!((checked.files, checked.missing, checked.changed), (8, 1, 0));
    let files = |status: Status| {
        let game = games(&vault).remove(0);
        let parts = game.parts.into_iter().filter_map(|part| part.file);
        let all = parts.chain(game.media.into_iter().map(|media| media.file));
        all.filter(|file| file.status == status).map(|file| file.path).collect::<Vec<_>>()
    };
    assert_eq!(files(Status::Missing), [lost]);
    assert_eq!(files(Status::Available).len(), 7);

    // The track comes back with another import, and the title stays.
    let source = tempdir().unwrap();
    fixtures::layout_a(source.path());
    let report = import(&vault, &read(source.path(), None));
    assert_eq!((report.games_added, report.restored.len()), (0, 1));
    assert_eq!(files(Status::Missing), [] as [String; 0]);
    let card = tempdir().unwrap();
    assert_eq!(export(&vault, &request(&vault, "es-de-linux", card.path())).games, 1);
    let list = fs::read_to_string(card.path().join("ES-DE/gamelists/psx/gamelist.xml")).unwrap();
    assert!(list.contains("<name>My Voyage</name>"), "{list}");
}

/// A playlist that leads to itself, a missing track, a path of another computer, two regions of
/// one title, a year alone, no stars and an empty description.
fn awkward(home: &Path) {
    let list = br#"<gameList>
        <game><path>./Lantern (Europe).cue</path><name>Lantern</name><rating>0</rating>
            <releasedate>19980000T000000</releasedate><desc></desc></game>
        <game><path>./Lantern (Japan).chd</path><name>Lantern</name></game>
    </gameList>"#;
    tree(
        home,
        &[
            ("ROMs/psx/Lantern (Europe).cue", b"FILE \"Lantern (Europe).bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n"),
            ("ROMs/psx/Lantern (Europe).bin", &fixtures::disc::raw(&fixtures::disc::ps1(31, "ABCD_000.03"), 2)),
            ("ROMs/psx/Lantern (Japan).chd", &fixtures::disc::chd(32, b"CHT2", None)),
            ("ROMs/psx/Circle.m3u", b"Circle.m3u\n"),
            ("ROMs/psx/Gap.cue", b"FILE \"Gap.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n"),
            ("ROMs/psx/Far.m3u", b"/Users/ada/Discs/Far (Disc 1).chd\n"),
            ("ES-DE/gamelists/psx/gamelist.xml", list),
            ("ES-DE/settings/es_settings.xml", b""),
        ],
    );
}

#[test]
fn first_conversion_names_broken_discs_and_keeps_awkward_values() {
    let home = tempdir().unwrap();
    awkward(home.path());
    let before = Snapshot::take(home.path());
    let (_dir, vault) = new_vault();
    let report = import(&vault, &read(home.path(), None));
    assert!(before.diff(&Snapshot::take(home.path())).is_empty());
    let notes: Vec<_> = report.notes.iter().map(|note| note.text.as_str()).collect();
    for note in [
        "This playlist leads back to Circle.m3u.",
        "Gap.cue names Gap.bin, which isn't there.",
        "Far.m3u names /Users/ada/Discs/Far (Disc 1).chd, which is outside the folder of these games, so it isn't brought in.",
    ] {
        assert!(notes.contains(&note), "{notes:?}");
    }
    let mut known: Vec<_> = games(&vault).iter().map(|game| game.title().to_string()).collect();
    known.sort();
    assert_eq!(known, ["Far", "Gap", "Lantern", "Lantern"]);

    let europe = games(&vault).into_iter().find(|game| game.parts.len() == 2).unwrap();
    assert_eq!(europe.shown(Field::ReleaseDate), Some("1998"));
    let edits = [(Field::Rating, Edit::Set("0".into())), (Field::Description, Edit::Clear)];
    vault.catalog.edit_details(europe.id, &edits).unwrap();

    let card = tempdir().unwrap();
    let there = b"<gameList>
	<game>
		<path>./Lantern (Europe).cue</path>
		<desc>An old text.</desc>
		<rating>0.4</rating>
	</game>
</gameList>
";
    tree(card.path(), &[("ES-DE/gamelists/psx/gamelist.xml", there)]);
    let report = export(&vault, &request(&vault, "es-de-linux", card.path()));
    assert_eq!(report.games, 2, "two regions of one title are two games");
    let missing: Vec<_> = report.skipped.iter().map(|item| item.reason.text()).collect();
    let far = "/Users/ada/Discs/Far (Disc 1).chd is missing in the vault.";
    assert_eq!(missing, [far, "Gap.bin is missing in the vault."]);
    let list = fs::read_to_string(card.path().join("ES-DE/gamelists/psx/gamelist.xml")).unwrap();
    // ES-DE shows no stars the same way as no rating.
    assert!(!list.contains("0.4") && !list.contains("An old text."), "{list}");
    assert_eq!(list.matches("<path>").count(), 2, "{list}");
    let date = report.losses.iter().find(|loss| loss.field == Some(Field::ReleaseDate)).unwrap();
    let example = date.example.as_ref().unwrap();
    assert_eq!((&*example.vault, &*example.destination), ("1998", "1998-01-01"));
}

/// RetroArch finds a picture by the title, with `&` and `?` both as `_`.
#[test]
fn first_conversion_to_retroarch_says_when_two_titles_share_one_picture() {
    let home = tempdir().unwrap();
    let list = br#"<gameList>
        <game><path>./One.gba</path><name>Moss &amp; Tide</name></game>
        <game><path>./Two.gba</path><name>Moss ? Tide</name></game>
    </gameList>"#;
    let covers = "ES-DE/downloaded_media/gba/covers";
    tree(
        home.path(),
        &[
            ("ROMs/gba/One.gba", &rom::gba(1)),
            ("ROMs/gba/Two.gba", &rom::gba(2)),
            ("ES-DE/gamelists/gba/gamelist.xml", list),
            ("ES-DE/settings/es_settings.xml", b""),
            (&format!("{covers}/One.png"), &png(10, 10, BLUE)),
            (&format!("{covers}/Two.png"), &png(10, 10, ORANGE)),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let card = tempdir().unwrap();
    let report = export(&vault, &request(&vault, "retroarch-linux", card.path()));
    let thumbnails = ".config/retroarch/thumbnails/Nintendo - Game Boy Advance/Named_Boxarts";
    assert_eq!(colour(&card.path().join(thumbnails).join("Moss _ Tide.png")), BLUE);
    let [skipped] = &report.skipped[..] else { panic!("{:?}", report.skipped) };
    assert_eq!(skipped.title.as_deref(), Some("Moss ? Tide"));
    assert_eq!(skipped.reason, Reason::NameTaken { by: "Moss & Tide".into() });
    assert_eq!(report.games, 2, "both games are there all the same");
}

#[test]
fn an_emulator_for_a_whole_console_is_kept_with_the_source_and_named_when_a_list_lacks_it() {
    let choice = "<alternativeEmulator>\n\t<label>SwanStation</label>\n</alternativeEmulator>\n";
    let games = "<gameList><game><path>./Orbit.chd</path><name>Orbit</name></game><game><path>./Kite.chd</path><name>Kite</name><altemulator>DuckStation (Standalone)</altemulator></game></gameList>";
    let home = tempdir().unwrap();
    let list = "ES-DE/gamelists/psx/gamelist.xml";
    tree(
        home.path(),
        &[
            ("ROMs/psx/Orbit.chd", b"orbit"),
            ("ROMs/psx/Kite.chd", b"kite"),
            ("ES-DE/settings/es_settings.xml", b""),
            (list, format!("{choice}{games}").as_bytes()),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let kept = |title: &str| {
        let records = vault.catalog.records(game(&vault, title).id).unwrap();
        records[0].1.extra.clone()
    };
    assert_eq!(kept("Orbit"), [("alternativeEmulator".to_string(), "SwanStation".to_string())]);
    assert_eq!(kept("Kite"), [], "it has a choice of its own");

    let there = tempdir().unwrap();
    let request = request(&vault, "es-de-linux", there.path());
    let report = export(&vault, &request);
    let named: Vec<String> = report.losses.iter().map(Loss::text).collect();
    assert!(named[0].starts_with("1 game has fields"), "{named:?}");
    assert!(named[0].ends_with("alternativeEmulator."), "{named:?}");

    let written = fs::read_to_string(there.path().join(list)).unwrap();
    fs::write(
        there.path().join(list),
        written.replace("<gameList>", &format!("{choice}<gameList>")),
    )
    .unwrap();
    let title = Edit::Set("The Orbit".into());
    vault.catalog.edit(&[game(&vault, "Orbit").id], Field::Title, &title).unwrap();
    export(&vault, &request);
    let written = fs::read_to_string(there.path().join(list)).unwrap();
    assert!(written.contains(choice) && written.contains("The Orbit"), "{written}");
}

/// The choice is in `/opt/retropie`, outside the folder of the export.
#[test]
fn a_report_for_retropie_names_the_emulator_choices_that_stay_behind() {
    let home = tempdir().unwrap();
    fixtures::layout_a(home.path());
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let voyage = game(&vault, "Voyage & Tide");
    vault.catalog.edit(&[voyage.id], Field::Emulator, &Edit::Set("lr-voyage".into())).unwrap();
    let there = tempdir().unwrap();
    let report = export(&vault, &request(&vault, "retropie", there.path()));
    let named: Vec<String> = report.losses.iter().map(Loss::text).collect();
    assert!(named.contains(&"1 edited emulator choice won't show.".to_string()), "{named:?}");
}
