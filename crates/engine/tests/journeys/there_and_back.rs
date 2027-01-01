use crate::support::*;
use engine::catalog::edits::Edit;
use engine::catalog::releases::Release;
use engine::export::report::LossKind;
use engine::import::{Choices, Goal, Source, plan};
use engine::vault::Vault;
use fixtures::{Snapshot, png, rom, tree};
use formats::detect::detect;
use formats::model::{Field, MediaType};
use formats::read;
use formats::rules::{self, Target};
use std::collections::BTreeMap;
use std::fs;
use tempfile::tempdir;

const PSX: &[u8] = br#"<?xml version="1.0"?>
<alternativeEmulator>
	<label>SwanStation</label>
</alternativeEmulator>
<gameList>
	<game>
		<path>./Sea/Voyage.m3u</path>
		<name>Voyage &amp; Tide</name>
		<sortname>Voyage</sortname>
		<rating>0.8</rating>
		<releasedate>19981003T000000</releasedate>
		<favorite>true</favorite>
	</game>
	<game>
		<path>./Lantern.m3u</path>
		<name>Lantern: The "Long" Night?</name>
		<desc>A walk
in the dark &lt;at last&gt;.</desc>
		<players>1-4</players>
	</game>
</gameList>
"#;

const GBA: &[u8] = br#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Orbit (World) (Rev 1).gba</path>
		<name>Orbit</name>
		<desc>A fictional racer.</desc>
		<rating>0.6</rating>
		<releasedate>19990412T000000</releasedate>
		<developer>Moss &amp; Co</developer>
		<publisher>Harbour</publisher>
		<genre>Racing</genre>
		<players>2</players>
		<completed>true</completed>
		<kidgame>true</kidgame>
		<playcount>7</playcount>
		<playtime>3600</playtime>
		<lastplayed>20240506T070809</lastplayed>
	</game>
	<game>
		<path>./Hacks/Drift.gba</path>
		<name>Oc&#233;an &#28023;</name>
		<hidden>true</hidden>
		<broken>true</broken>
	</game>
</gameList>
"#;

pub fn library(home: &std::path::Path) {
    fixtures::layout_a(home);
    let art = |file: &str| format!("ES-DE/downloaded_media/{file}");
    tree(
        home,
        &[
            (
                "ES-DE/settings/es_settings.xml",
                b"<?xml version=\"1.0\"?>\n<string name=\"ROMDirectory\" value=\"\" />\n",
            ),
            ("ES-DE/gamelists/psx/gamelist.xml", PSX),
            ("ES-DE/gamelists/gba/gamelist.xml", GBA),
            ("ROMs/psx/Lantern.m3u/Lantern.m3u", b"Lantern (Disc 1).chd\nLantern (Disc 2).chd\n"),
            ("ROMs/psx/Lantern.m3u/Lantern (Disc 1).chd", &fixtures::disc::chd(11, b"CHT2", None)),
            ("ROMs/psx/Lantern.m3u/Lantern (Disc 2).chd", &fixtures::disc::chd(12, b"CHT2", None)),
            ("ROMs/gba/Orbit (World) (Rev 1).gba", &rom::gba(21)),
            ("ROMs/gba/Hacks/Drift.gba", &rom::gba(22)),
            ("ROMs/snes/Dr. Moss.sfc", &rom::snes(23, false)),
            (&art("psx/covers/Lantern.m3u.png"), &png(500, 700, [10, 200, 10])),
            (&art("gba/covers/Orbit (World) (Rev 1).png"), &png(300, 300, [20, 20, 220])),
            (&art("gba/screenshots/Orbit (World) (Rev 1).png"), &png(240, 160, [220, 220, 20])),
            (&art("gba/marquees/Orbit (World) (Rev 1).png"), &png(200, 80, [220, 20, 220])),
            (&art("gba/videos/Orbit (World) (Rev 1).mp4"), b"moving pictures"),
            (&art("gba/covers/Hacks/Drift.png"), &png(200, 300, [90, 60, 30])),
            (&art("snes/covers/Dr. Moss.png"), &png(200, 300, [250, 130, 0])),
        ],
    );
}

/// What the device leaves on its card before the first export, by product.
fn device_files(target: &Target) -> &'static [&'static str] {
    match target.id.as_str() {
        "retroarch-windows" => return &["retroarch.exe", "retroarch.cfg"],
        "retroarch-linux" => return &[".config/retroarch/retroarch.cfg"],
        "retroarch-flatpak" => {
            return &[".var/app/org.libretro.RetroArch/config/retroarch/retroarch.cfg"];
        }
        _ => {}
    }
    match target.product.as_str() {
        "es-de" => &["ES-DE/settings/es_settings.xml", "ES-DE/gamelists/"],
        "emudeck" => &[
            "Emulation/bios/",
            "Emulation/saves/",
            "Emulation/storage/",
            "Emulation/tools/launchers/",
        ],
        "retrodeck" => &["retrodeck/bios/", "retrodeck/ES-DE/settings/es_settings.xml"],
        "batocera" => &["system/batocera.conf"],
        "emuelec" => &["bios/"],
        "knulli" => &["system/knulli.conf"],
        "retrobat" => &["retrobat.ini", "RetroBat.exe"],
        "recalbox" => &["system/recalbox.conf"],
        "retropie" => &["RetroPie/BIOS/"],
        "arkos" | "darkos" | "darkosre" => &["bios/", "launchimages/", "bgmusic/"],
        "rocknix" => &["roms/bios/", "roms/savestates/"],
        "amberelec" => &["bios/", "bezels/", "BGM/"],
        "onion" => &[".tmp_update/onionVersion/version.txt"],
        "miyoo-stock" => &["Emu/", "App/", "miyoo/"],
        "trimui" => &["Emus/"],
        "crossmix" => &["Emus/", "Apps/SystemTools/"],
        "spruceos" => &["spruce/"],
        "allium" => &[".allium/"],
        "koriki" => &["Koriki/"],
        "garlicos" => &["CFW/skin/settings.json"],
        "anbernic-stock" => &["saves_RA/"],
        "minui" => &[".system/rg35xx/paks/"],
        "nextui" => &[".userdata/shared/game_logs.sqlite"],
        "muos" => &["MUOS/info/catalogue/"],
        "hyperspin" => &["HyperSpin.exe", "Databases/", "Media/"],
        "retrofe" => &["settings.conf", "collections/", "layouts/"],
        "lakka" => &["savefiles/", "savestates/", "remappings/"],
        "ludo" => &[".local/share/ludo/playlists/"],
        "pegasus" if target.id == "pegasus" => &[".config/pegasus-frontend/settings.txt"],
        "pegasus" => &["pegasus-frontend/settings.txt"],
        "cannoli" => &["Config/cannoli.db"],
        "attract-mode" => &["attract.cfg"],
        _ => &[],
    }
}

fn edit(vault: &Vault) {
    let id = |title| game(vault, title).id;
    let set = |title, field, value: &str| {
        vault.catalog.edit(&[id(title)], field, &Edit::Set(value.into())).unwrap()
    };
    set("Lantern: The \"Long\" Night?", Field::Rating, "0");
    set("Lantern: The \"Long\" Night?", Field::Players, "1");
    set("Lantern: The \"Long\" Night?", Field::ReleaseDate, "1998");
    set("Océan 海", Field::Rating, "0.86");
    set("Océan 海", Field::Series, "Harbour");
    set("Océan 海", Field::ReleaseDate, "1998-10");
    set("Océan 海", Field::Language, "En; Fr");
    set("Océan 海", Field::Genre, "Racing; Puzzle");
    set("Océan 海", Field::Players, "1-4");
    vault
        .catalog
        .edit(&[id("Lantern: The \"Long\" Night?")], Field::Description, &Edit::Clear)
        .unwrap();
    set("Orbit", Field::Title, "Orbit & Moon = 100%");
    let voyage = game(vault, "Voyage & Tide");
    vault.catalog.choose_main_media(voyage.media[1].id, MediaType::Cover).unwrap();
}

/// Which games lost each detail and each kind of artwork, by comparing both vaults.
#[derive(Default)]
struct Lost {
    fields: BTreeMap<Field, Vec<String>>,
    media: BTreeMap<MediaType, Vec<String>>,
    alternates: BTreeMap<MediaType, Vec<String>>,
}

/// A program shows no stars and one player when it has no value, so nothing is lost with them.
const SAME_AS_NOTHING: [(Field, &str); 2] = [(Field::Rating, "0"), (Field::Players, "1")];

/// A file name can bring these back although the target has no place for them.
const FROM_FILE_NAMES: [Field; 3] = [Field::Region, Field::Revision, Field::SortTitle];

fn compare(target: &Target, ours: &Release, theirs: &Release, lost: &mut Lost) {
    let title = || ours.title().to_string();
    let (before, after) = (shown(ours), shown(theirs));
    for (field, value) in &before {
        let is_same = SAME_AS_NOTHING.contains(&(*field, value))
            && target.field(*field).is_some()
            && !after.contains_key(field);
        if after.get(field) != Some(value) && !is_same {
            lost.fields.entry(*field).or_default().push(title());
        }
    }
    let new: Vec<&Field> = after.keys().filter(|field| !before.contains_key(field)).collect();
    assert!(new.iter().all(|field| FROM_FILE_NAMES.contains(field)), "{new:?} came from nowhere");
    let count = |game: &Release| {
        let mut count: BTreeMap<MediaType, usize> = BTreeMap::new();
        game.media.iter().for_each(|media| *count.entry(media.kind).or_default() += 1);
        count
    };
    let (before, after) = (count(ours), count(theirs));
    for (kind, files) in &before {
        match after.get(kind) {
            None => lost.media.entry(*kind).or_default().push(title()),
            Some(there) if there < files => {
                lost.alternates.entry(*kind).or_default().push(title());
            }
            Some(_) => {}
        }
    }
    assert!(after.keys().all(|kind| before.contains_key(kind)), "{after:?} of {before:?}");
}

/// The library goes to a card and from there into a new vault. All games and their main
/// pictures arrive, and the report named every detail that didn't.
fn there_and_back(vault: &Vault, target: &str) {
    let target = rules::get(target).unwrap();
    let id = &target.id;
    let dir = tempdir().unwrap();
    // EmuELEC's card has nothing of its own but the name.
    let card = &dir.path().join(if id == "emuelec" { "EEROMS" } else { "card" });
    fs::create_dir(card).unwrap();
    for file in device_files(target) {
        fixtures::write(card, file, b"");
    }
    let report = export(vault, &request(vault, id, card));
    let before = Snapshot::take(card);
    let (_dir, other) = new_vault();
    // RetroArch names the folders as the device sees them. The suggestion is the answer.
    let source = read_answering(card);
    // ArkOS and dArkOS look the same.
    let is_known = detect(card).iter().any(|found| found.product == target.product);
    assert!(is_known, "{id} isn't recognised");
    let came = import_with(&other, &source, &answers(target, &source));
    let saves = came.saves.map_or(0, |saves| saves.files);
    assert_eq!((came.questions, saves), (0, 0), "{id}");
    assert!(before.diff(&Snapshot::take(card)).is_empty(), "{id}: the card changed");

    let mut lost = Lost::default();
    let mut back = games(&other);
    let mut arrived = BTreeMap::new();
    for game in games(vault) {
        let same =
            |other: &Release| other.system == game.system && content(other) == content(&game);
        let at = back.iter().position(same);
        let mut theirs = back.remove(at.unwrap_or_else(|| panic!("{id}: no {}", game.title())));
        if *id == "ludo" {
            // Its one picture is in the folder for screenshots, and the export put the cover there.
            theirs.media.iter_mut().for_each(|media| media.kind = MediaType::Cover);
        }
        compare(target, &game, &theirs, &mut lost);
        let main = |vault, game| {
            let all = pictures(vault, game).into_iter();
            all.map(|(kind, colours)| (kind, colours[0])).collect::<BTreeMap<_, _>>()
        };
        let ours = main(vault, &game);
        for (kind, colour) in main(&other, &theirs) {
            assert_eq!(colour, ours[&kind], "{id}: {kind} of {}", game.title());
        }
        arrived.insert(game.title().to_string(), shown(&theirs));
    }
    assert_eq!(back.len(), 0, "{id}: more games than there were");

    for field in Field::ALL {
        let named = report.losses.iter().filter(|loss| loss.field == Some(*field));
        let named: usize = named.map(|loss| loss.games).sum();
        let seen = lost.fields.get(field).map_or(&[][..], Vec::as_slice);
        let is_exact = named == seen.len() || named > seen.len() && FROM_FILE_NAMES.contains(field);
        assert!(is_exact, "{id}: {field} of {seen:?} is lost, and the report says {named}");
    }
    for (kind, seen) in [(LossKind::Media, &lost.media), (LossKind::Alternate, &lost.alternates)] {
        let named = report.losses.iter().filter(|loss| loss.kind == kind);
        let named: BTreeMap<_, _> = named.map(|l| (l.media.unwrap(), l.games)).collect();
        let seen: BTreeMap<_, _> = seen.iter().map(|(kind, games)| (*kind, games.len())).collect();
        assert_eq!(named, seen, "{id}: {kind}");
    }
    // What the report says a launcher shows instead is what is there.
    for loss in report.losses.iter().filter(|loss| loss.kind == LossKind::Changed) {
        let example = loss.example.as_ref().unwrap();
        // Koriki has titles only for a console with an alias file, and this card has none.
        if *id == "koriki" {
            continue;
        }
        let there = arrived[&example.title].get(&loss.field.unwrap());
        assert_eq!(there, Some(&example.destination), "{id}: {}", loss.text());
    }
}

/// What the slots of the target hold, for a source that can't say it itself.
fn answers(target: &Target, source: &Source) -> Choices {
    let plan = plan(source, &Choices::default(), &Goal::default()).unwrap();
    let kind = |name: &str| target.media.iter().find(|slot| slot.name == name).unwrap().from[0];
    let artwork = plan.artwork.iter().map(|folder| (folder.id.clone(), kind(&folder.name)));
    Choices { artwork: artwork.collect(), ..Choices::default() }
}

/// Side by side, because every target means writing and reading a whole library.
fn all_there_and_back(targets: &[&str]) {
    let home = tempdir().unwrap();
    library(home.path());
    let before = Snapshot::take(home.path());
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), Some(&home.path().join("Alternates"))));
    assert!(before.diff(&Snapshot::take(home.path())).is_empty(), "the source changed");
    edit(&vault);
    std::thread::scope(|scope| {
        for target in targets {
            let vault = vault.handle().unwrap();
            scope.spawn(move || there_and_back(&vault, target));
        }
    });
}

const ES_DE: [&str; 7] = [
    "es-de-windows",
    "es-de-linux",
    "es-de-macos",
    "es-de-android",
    "emudeck",
    "emudeck-windows",
    "retrodeck",
];
const EMULATION_STATION: [&str; 13] = [
    "batocera",
    "knulli",
    "retrobat",
    "recalbox-9",
    "recalbox-10.0",
    "recalbox-10.1",
    "retropie",
    "arkos",
    "darkos",
    "darkosre",
    "rocknix",
    "amberelec",
    "emuelec",
];
const HANDHELDS: [&str; 9] = [
    "onion",
    "miyoo-stock",
    "trimui",
    "crossmix",
    "spruceos",
    "allium",
    "koriki",
    "garlicos",
    "anbernic-stock",
];
const CABINETS: [&str; 2] = ["hyperspin", "retrofe"];
const MINUI_AND_MUOS: [&str; 6] = ["minui", "nextui", "myminui", "pakui", "muos", "cannoli"];
const DESKTOP: [&str; 2] = ["attract-mode", "attract-mode-plus"];
const RETROARCH: [&str; 7] = [
    "retroarch-windows",
    "retroarch-macos",
    "retroarch-linux",
    "retroarch-flatpak",
    "retroarch-android",
    "lakka",
    "ludo",
];
const ANDROID_LAUNCHERS: [&str; 1] = ["daijisho"];
const PEGASUS: [&str; 2] = ["pegasus", "pegasus-android"];

#[test]
fn es_de_and_its_bundles_lose_only_what_the_report_names() {
    all_there_and_back(&ES_DE);
}

#[test]
fn emulationstation_systems_lose_only_what_the_report_names() {
    all_there_and_back(&EMULATION_STATION);
}

#[test]
fn handhelds_lose_only_what_the_report_names() {
    all_there_and_back(&HANDHELDS);
}

#[test]
fn the_minui_family_muos_and_plain_folders_lose_only_what_the_report_names() {
    all_there_and_back(&MINUI_AND_MUOS);
    all_there_and_back(&["folders"]);
}

#[test]
fn cabinet_launchers_lose_only_what_the_report_names() {
    all_there_and_back(&CABINETS);
}

#[test]
fn launchbox_loses_only_what_the_report_names() {
    all_there_and_back(&["launchbox"]);
}

#[test]
fn desktop_launchers_lose_only_what_the_report_names() {
    all_there_and_back(&DESKTOP);
}

#[test]
fn retroarch_lakka_and_ludo_lose_only_what_the_report_names() {
    // Ludo keeps the `"` of a title in the name of its picture, which no Windows drive can hold.
    let targets = if cfg!(windows) { &RETROARCH[..6] } else { &RETROARCH[..] };
    all_there_and_back(targets);
}

#[test]
fn android_launchers_lose_only_what_the_report_names() {
    all_there_and_back(&ANDROID_LAUNCHERS);
}

#[test]
fn pegasus_loses_only_what_the_report_names() {
    all_there_and_back(&PEGASUS);
}

#[test]
fn every_target_is_read_back_or_has_no_reader_yet() {
    let tried = [
        &ES_DE[..],
        &EMULATION_STATION,
        &HANDHELDS,
        &MINUI_AND_MUOS,
        &RETROARCH,
        &CABINETS,
        &DESKTOP,
        &PEGASUS,
    ];
    let tried = [tried.concat(), ANDROID_LAUNCHERS.to_vec(), vec!["folders", "launchbox"]].concat();
    // OpenEmu's library is read, but what an export makes for it is a plain folder to drag into
    // its window. `cards.rs` has that one.
    for target in rules::all().iter().filter(|target| target.id != "openemu") {
        let is_tried = tried.contains(&target.id.as_str());
        assert_eq!(is_tried, read::can_read(&target.product), "{}", target.id);
    }
}
