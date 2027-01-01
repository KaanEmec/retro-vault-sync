use super::*;
use crate::detect::detect;
use crate::model::{Field, MediaType, SourceEntry};
use fixtures::{Snapshot, cover, layout_a, write};
use tempfile::TempDir;

mod es_de_read_emudeck;
mod es_de_read_retrodeck;

const LIST: &str = r#"<?xml version="1.0"?>
<alternativeEmulator>
	<label>SwanStation</label>
</alternativeEmulator>
<gameList>
	<game><path>./Sea/Voyage.chd</path><name>Voyage</name><rating>0.8</rating><playtime>3600</playtime><favorite>true</favorite></game>
	<game><path>./Orbit.m3u</path><name>Orbit</name><shelf>B2</shelf></game>
	<game><path>Lost.chd</path><name>Lost</name></game>
</gameList>
"#;

fn list(games: &str) -> String {
    format!("<?xml version=\"1.0\"?>\n<gameList>\n{games}\n</gameList>\n")
}

fn game(path: &str, name: &str) -> String {
    format!("\t<game>\n\t\t<path>{path}</path>\n\t\t<name>{name}</name>\n\t</game>")
}

fn settings(games: &str, media: &str) -> String {
    format!(
        r#"<?xml version="1.0"?>
<bool name="LegacyGamelistFileLocation" value="false" />
<string name="ROMDirectory" value="{games}" />
<string name="MediaDirectory" value="{media}" />
<string name="ScraperUsernameScreenScraper" value="invented-login" />
<string name="ScraperPasswordScreenScraper" value="invented-word" />
"#
    )
}

struct Files(TempDir);

impl Files {
    fn new(files: &[(&str, &str)]) -> Files {
        let files_in = Files(tempfile::tempdir().unwrap());
        for (path, text) in files {
            files_in.add(path, text);
        }
        files_in
    }

    fn add(&self, path: &str, text: &str) {
        write(self.0.path(), path, text.as_bytes());
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }

    fn text(&self, path: &str) -> String {
        self.at(path).to_string_lossy().into_owned()
    }

    /// Recognises and reads the folder, as the app does.
    fn found(&self, path: &str) -> Found {
        detect(&self.at(path)).remove(0)
    }

    fn read(&self, path: &str) -> SourceLibrary {
        crate::read::read(&self.found(path)).unwrap()
    }
}

fn entry<'a>(library: &'a SourceLibrary, key: &str) -> &'a SourceEntry {
    let found = library.entries.iter().find(|e| e.key == key);
    found.unwrap_or_else(|| panic!("no {key}"))
}

fn codes(library: &SourceLibrary) -> Vec<&str> {
    library.notes.iter().map(|note| note.code.as_str()).collect()
}

fn keys(library: &SourceLibrary) -> Vec<&str> {
    library.entries.iter().map(|entry| entry.key.as_str()).collect()
}

/// The fixture of the research card. The games lie outside the home folder.
fn card_fixture() -> Files {
    let files = Files::new(&[
        ("home/ES-DE/gamelists/psx/gamelist.xml", LIST),
        ("home/ES-DE/collections/custom-Harbour.cfg", "%ROMPATH%/psx/Sea/Voyage.chd\n"),
        ("home/ES-DE/downloaded_media/psx/covers/Sea/Voyage.jpg", "cover"),
        ("home/ES-DE/downloaded_media/psx/covers/Orbit.m3u.png", "cover"),
        ("data/ROMs/psx/Sea/Voyage.chd", "disc"),
        ("data/ROMs/psx/Orbit.m3u/Orbit.m3u", "Orbit (Disc 1).chd\nOrbit (Disc 2).chd\n"),
        ("data/ROMs/psx/Orbit.m3u/Orbit (Disc 1).chd", "one"),
        ("data/ROMs/psx/Orbit.m3u/Orbit (Disc 2).chd", "two"),
    ]);
    files.add("home/ES-DE/settings/es_settings.xml", &settings(&files.text("data/ROMs"), ""));
    files
}

mod es_de_read {
    use super::*;

    #[test]
    fn the_card_fixture_gives_the_expected_records() {
        let files = card_fixture();
        let library = files.read("home");
        assert_eq!(keys(&library), ["psx/Sea/Voyage.chd", "psx/Orbit.m3u"]);

        let voyage = entry(&library, "psx/Sea/Voyage.chd");
        let fields = [
            (Field::Title, "Voyage".to_string()),
            (Field::Rating, "0.8".into()),
            (Field::PlayTime, "3600".into()),
            (Field::Favorite, "true".into()),
        ];
        assert_eq!(voyage.fields, fields.into());
        assert_eq!(voyage.media.len(), 1);
        assert_eq!(voyage.media[0].kind, MediaType::Cover);
        assert!(voyage.media[0].path.ends_with("covers/Sea/Voyage.jpg"));

        let orbit = entry(&library, "psx/Orbit.m3u");
        assert!(orbit.path.is_dir());
        // The second one is the choice for the whole console.
        let extra = [("shelf", "B2"), ("alternativeEmulator", "SwanStation")];
        assert_eq!(orbit.extra, extra.map(|(name, value)| (name.into(), value.into())));
        assert!(orbit.media[0].path.ends_with("covers/Orbit.m3u.png"));

        assert_eq!(library.collections.len(), 1);
        assert_eq!(library.collections[0].name, "Harbour");
        assert_eq!(library.collections[0].entries, ["psx/Sea/Voyage.chd"]);
        assert!(library.collections[0].missing.is_empty());

        assert_eq!(library.systems.len(), 1);
        assert_eq!(library.systems[0].system.as_deref(), Some("psx"));
        assert_eq!(codes(&library), ["system-emulator", "ignored-entry"]);
        assert!(library.notes[0].text.contains("SwanStation"));
        assert!(library.notes[1].path.as_ref().unwrap().ends_with("Lost.chd"));
    }

    #[test]
    fn an_entry_without_its_file_is_kept_apart_with_its_details_and_cover() {
        let games = format!("{}{}", game("./Tide.sfc", "Tide"), game("./Gone.sfc", "Gone Again"));
        let files = Files::new(&[
            ("ES-DE/gamelists/snes/gamelist.xml", &list(&games)),
            ("ES-DE/downloaded_media/snes/covers/Gone.png", "cover"),
            ("ROMs/snes/Tide.sfc", ""),
        ]);
        let library = files.read("");
        assert_eq!(keys(&library), ["snes/Tide.sfc"]);
        let gone = &library.unfiled[0];
        assert_eq!(
            (gone.key.as_str(), gone.fields[&Field::Title].as_str()),
            ("snes/Gone.sfc", "Gone Again")
        );
        assert!(gone.media[0].path.ends_with("covers/Gone.png"));
        assert!(codes(&library).contains(&"entry-without-file"));
        assert!(!codes(&library).contains(&"artwork-without-game"), "the cover has its entry");
    }

    #[test]
    fn layout_a_is_read_with_its_cover_and_unknown_field() {
        let temp = tempfile::tempdir().unwrap();
        layout_a(temp.path());
        let library = crate::read::read(&detect(temp.path()).remove(0)).unwrap();
        assert_eq!((library.product.as_str(), library.entries.len()), ("es-de", 1));
        let voyage = &library.entries[0];
        assert_eq!(voyage.key, "psx/Sea/Voyage.m3u");
        let expected = [
            (Field::Title, "Voyage & Tide".to_string()),
            (Field::SortTitle, "Voyage".into()),
            (Field::Rating, "0.8".into()),
            (Field::ReleaseDate, "1998-10-03".into()),
            (Field::Favorite, "true".into()),
        ];
        assert_eq!(voyage.fields, expected.into());
        assert_eq!(voyage.extra, [("x-fixture".to_string(), "keep this field".to_string())]);
        assert_eq!(std::fs::read(&voyage.media[0].path).unwrap(), cover());
        assert_eq!(library.notes, []);
    }

    #[test]
    fn the_scraper_login_is_never_kept() {
        let library = card_fixture().read("home");
        let everything = serde_json::to_string(&library).unwrap();
        assert!(!everything.contains("invented") && !everything.contains("es_settings"));
    }

    #[test]
    fn reading_changes_nothing() {
        let files = card_fixture();
        let before = Snapshot::take(files.0.path());
        files.read("home");
        assert!(before.diff(&Snapshot::take(files.0.path())).is_empty());
    }

    #[test]
    fn one_answer_finds_every_folder_of_another_computer() {
        let files = card_fixture();
        let far = settings("/home/gone/ROMs", "/home/gone/art");
        files.add("home/ES-DE/settings/es_settings.xml", &far);
        files.add("data/art/psx/videos/Sea/Voyage.mp4", "film");
        let absolute = game("/home/gone/ROMs/psx/Sea/Voyage.chd", "Voyage");
        files.add("home/ES-DE/gamelists/psx/gamelist.xml", &list(&absolute));

        let mut found = files.found("home");
        let error = crate::read::read(&found).unwrap_err();
        let ReadError::FolderMissing { holds, configured, suggestion, games, .. } = error else {
            panic!("{error}")
        };
        assert_eq!((holds, configured.as_str(), suggestion), ("games", "/home/gone/ROMs", None));
        assert_eq!(games, None, "nothing is left without this folder");

        found.moved.insert(configured, files.at("data/ROMs"));
        let library = crate::read::read(&found).unwrap();
        assert_eq!(keys(&library), ["psx/Sea/Voyage.chd"]);
        let voyage = entry(&library, "psx/Sea/Voyage.chd");
        assert_eq!(voyage.fields[&Field::Title], "Voyage");
        assert_eq!(voyage.media[0].kind, MediaType::Video);
        assert_eq!(library.notes, []);
    }

    #[test]
    fn a_folder_beside_the_library_is_suggested() {
        let files = card_fixture();
        files.add("home/ES-DE/settings/es_settings.xml", &settings(r"D:\Games\ROMs", ""));
        files.add("home/Games/ROMs/psx/Voyage.chd", "disc");
        let error = crate::read::read(&files.found("home")).unwrap_err();
        let ReadError::FolderMissing { suggestion, .. } = error else { panic!("{error}") };
        assert_eq!(suggestion, Some(files.at("home/Games/ROMs")));
    }

    #[test]
    fn missing_artwork_can_be_left_out() {
        let files = card_fixture();
        let far = settings(&files.text("data/ROMs"), "/media/gone");
        files.add("home/ES-DE/settings/es_settings.xml", &far);
        let mut found = files.found("home");
        let error = crate::read::read(&found).unwrap_err();
        assert!(matches!(error, ReadError::FolderMissing { holds: "artwork", .. }));
        found.moved.insert("/media/gone".into(), PathBuf::new());
        let library = crate::read::read(&found).unwrap();
        assert!(library.entries.iter().all(|entry| entry.media.is_empty()));
    }

    #[test]
    fn a_home_folder_without_games_is_a_question() {
        let files = Files::new(&[("ES-DE/settings/es_settings.xml", ""), ("ES-DE/gamelists/", "")]);
        let error = crate::read::read(&files.found("")).unwrap_err();
        let ReadError::FolderMissing { configured, .. } = error else { panic!("{error}") };
        assert_eq!(configured, "~/ROMs");
    }

    #[test]
    fn png_comes_before_jpg_and_other_files_are_no_artwork() {
        let files = Files::new(&[
            ("ES-DE/gamelists/snes/gamelist.xml", &list(&game("./Tide.sfc", "Tide"))),
            ("ES-DE/downloaded_media/snes/covers/Tide.jpg", ""),
            ("ES-DE/downloaded_media/snes/covers/Tide.png", ""),
            ("ES-DE/downloaded_media/snes/covers/Tide.txt", ""),
            ("ES-DE/downloaded_media/snes/marquees/Tide.png", ""),
            ("ES-DE/downloaded_media/snes/manuals/Tide.pdf", ""),
            ("ES-DE/downloaded_media/snes/custom/Tide.png", ""),
            ("ES-DE/downloaded_media/CLEANUP/2026/snes/covers/Tide.png", ""),
            ("ROMs/snes/Tide.sfc", ""),
        ]);
        let library = files.read("");
        let media = &library.entries[0].media;
        let covers = media.iter().filter(|m| m.kind == MediaType::Cover).map(|m| &m.path);
        let types: Vec<_> = covers.map(|path| path.extension().unwrap()).collect();
        assert_eq!(types, ["png", "jpg"]);
        let kinds: Vec<_> = media.iter().map(|m| m.kind).collect();
        assert!(kinds.contains(&MediaType::Logo), "marquees hold logos");
        assert!(kinds.contains(&MediaType::Manual) && kinds.contains(&MediaType::Other));
        assert_eq!(media.len(), 5);
    }

    #[test]
    fn artwork_of_a_game_without_an_entry_is_kept() {
        let files = Files::new(&[
            ("ES-DE/gamelists/psx/gamelist.xml", &list("")),
            ("ES-DE/downloaded_media/psx/covers/Sea/Tide.png", ""),
            ("ES-DE/downloaded_media/psx/covers/Nothing.png", ""),
            ("ROMs/psx/Sea/Tide.bin", ""),
            ("ROMs/psx/Sea/Tide.cue", ""),
        ]);
        let library = files.read("");
        assert_eq!(keys(&library), ["psx/Sea/Tide.cue"]);
        assert!(library.entries[0].fields.is_empty());
        assert_eq!(codes(&library), ["artwork-without-game"]);
    }

    #[test]
    fn artwork_belongs_to_a_file_before_a_folder_of_the_same_name() {
        let files = Files::new(&[
            ("ES-DE/gamelists/mame/gamelist.xml", &list("")),
            ("ES-DE/downloaded_media/mame/covers/orbitk.png", ""),
            ("ROMs/mame/orbitk.zip", ""),
            ("ROMs/mame/orbitk/orbitk.chd", ""),
        ]);
        assert_eq!(keys(&files.read("")), ["mame/orbitk.zip"]);
    }

    #[test]
    fn two_entries_with_one_name_share_the_artwork() {
        let games = [game("./Tide.cue", "Tide"), game("./Tide.m3u", "Tide")].concat();
        let files = Files::new(&[
            ("ES-DE/gamelists/psx/gamelist.xml", &list(&games)),
            ("ES-DE/downloaded_media/psx/covers/Tide.png", ""),
            ("ROMs/psx/Tide.cue", ""),
            ("ROMs/psx/Tide.m3u", ""),
        ]);
        assert!(files.read("").entries.iter().all(|entry| entry.media.len() == 1));
    }

    #[test]
    fn what_a_list_or_collection_cannot_find_is_reported() {
        let games = [
            game("./Gone.sfc", "Gone"),
            game("./../psx/Voyage.chd", "Outside"),
            game("./Shelf", "A folder"),
            "<folder><path>./Shelf</path><name>Shelf</name><desc>Mine</desc></folder>".into(),
        ];
        let files = Files::new(&[
            ("ES-DE/gamelists/snes/gamelist.xml", &list(&games.concat())),
            ("ES-DE/gamelists/nes/gamelist.xml", &list("")),
            ("ES-DE/gamelists/gba/gamelist.xml", "<gameList><game>"),
            (
                "ES-DE/collections/custom-Mine.cfg",
                "%ROMPATH%/snes/Gone.sfc\n/a/ROMs/psx/Voyage.chd\n",
            ),
            ("ROMs/snes/Shelf/Tide.sfc", ""),
            ("ROMs/snes/gamelist.xml", &list(&game("./Shelf/Tide.sfc", "Years old"))),
            ("ROMs/psx/Voyage.chd", ""),
            ("ROMs/gba/Orbit.gba", ""),
        ]);
        let library = files.read("");
        assert_eq!(library.entries, []);
        let mut found = codes(&library);
        found.sort();
        let expected = [
            "broken-list",
            "entry-outside",
            "entry-without-file",
            "folder-details",
            "ignored-entry",
            "list-without-folder",
            "other-list",
        ];
        assert_eq!(found, expected);
        assert_eq!(library.collections[0].entries, ["psx/Voyage.chd"]);
        assert_eq!(library.collections[0].missing, ["%ROMPATH%/snes/Gone.sfc"]);
    }

    #[test]
    fn a_list_beside_the_games_counts_only_when_it_is_switched_on() {
        let files = Files::new(&[
            ("ES-DE/gamelists/snes/gamelist.xml", &list(&game("./Tide.sfc", "New"))),
            ("ROMs/snes/gamelist.xml", &list(&game("./Tide.sfc", "Beside"))),
            ("ROMs/snes/Tide.sfc", ""),
        ]);
        assert_eq!(files.read("").entries[0].fields[&Field::Title], "New");
        let on = r#"<bool name="LegacyGamelistFileLocation" value="true" />"#;
        files.add("ES-DE/settings/es_settings.xml", on);
        assert_eq!(files.read("").entries[0].fields[&Field::Title], "Beside");
    }

    #[test]
    fn a_custom_system_can_have_another_folder() {
        let systems = "<?xml version=\"1.0\"?>\n<systemList>\n<system><name>shelf</name>\
            <path>%ROMPATH%/My &amp; Games</path><platform>snes</platform></system>\n</systemList>";
        let files = Files::new(&[
            ("ES-DE/custom_systems/es_systems.xml", systems),
            ("ES-DE/gamelists/shelf/gamelist.xml", &list(&game("./Tide.sfc", "Tide"))),
            ("ES-DE/downloaded_media/shelf/covers/Tide.png", ""),
            ("ROMs/My & Games/Tide.sfc", ""),
        ]);
        let library = files.read("");
        assert_eq!(library.systems[0].folder, "My & Games");
        assert_eq!(library.systems[0].system.as_deref(), Some("snes"));
        assert_eq!(library.entries[0].media.len(), 1);
        assert_eq!(library.settings[0].path, files.at("ES-DE/custom_systems/es_systems.xml"));
    }

    #[test]
    fn unreadable_settings_leave_the_usual_folders() {
        let files = Files::new(&[
            ("ES-DE/settings/es_settings.xml", "<string name="),
            ("ES-DE/gamelists/snes/gamelist.xml", &list(&game("./Tide.sfc", "Tide"))),
            ("ROMs/snes/Tide.sfc", ""),
            ("ROMs/nes/systeminfo.txt", ""),
        ]);
        let library = files.read("");
        assert_eq!((library.entries.len(), library.systems.len()), (1, 1));
        assert_eq!(codes(&library), ["broken-config"]);
    }
}

/// Asking about a folder on a server that isn't there takes 20 seconds.
#[test]
fn no_server_that_only_the_settings_and_lists_name_is_contacted() {
    let start = std::time::Instant::now();
    let server = r"\\192.0.2.7\games";
    let files = Files::new(&[
        ("ES-DE/settings/es_settings.xml", &settings(server, server)),
        ("ES-DE/gamelists/snes/gamelist.xml", &list("")),
        ("ROMs/snes/Orbit.sfc", "1"),
    ]);
    let problem = crate::read::read(&files.found("ES-DE")).unwrap_err();
    assert!(matches!(problem, ReadError::FolderMissing { holds: "games", .. }), "{problem:?}");

    files.add("ES-DE/settings/es_settings.xml", &settings(&files.text("ROMs"), &files.text("m")));
    std::fs::create_dir(files.at("m")).unwrap();
    let far = r"\\192.0.2.7\games\snes\Tide.sfc";
    files.add("ES-DE/gamelists/snes/gamelist.xml", &list(&game(far, "Tide")));
    files
        .add("ES-DE/collections/custom-Harbour.cfg", &format!("{far}\n%ROMPATH%/snes/Orbit.sfc\n"));
    let system =
        format!("<systemList><system><name>far</name><path>{server}</path></system></systemList>");
    files.add("ES-DE/custom_systems/es_systems.xml", &system);
    let library = files.read("ES-DE");
    assert_eq!(library.collections[0].entries, ["snes/Orbit.sfc"]);
    assert_eq!(library.collections[0].missing, [far]);
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}
