use super::*;
use crate::detect::detect;
use tempfile::TempDir;

fn tree(files: &[&str]) -> TempDir {
    let temp = tempfile::tempdir().unwrap();
    for file in files {
        fixtures::write(temp.path(), file, b"x");
    }
    temp
}

/// Folder names and consoles, with `?` for a question.
fn consoles(root: &Path) -> Vec<(String, String)> {
    let found = detect(root).remove(0);
    let library = crate::read::read(&found).unwrap();
    assert_eq!((library.product.as_str(), library.entries.len()), ("folders", 0));
    let system = |s: SourceSystem| (s.folder, s.system.unwrap_or("?".into()));
    library.systems.into_iter().map(system).collect()
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

mod folders_read {
    use super::*;

    #[test]
    fn console_folders_are_found_by_any_known_name() {
        let games = tree(&["PS1/Voyage.chd", "Super Nintendo/Tide.sfc", "megadrive/Orbit.md"]);
        let expected = [("PS1", "psx"), ("Super Nintendo", "snes"), ("megadrive", "megadrive")];
        assert_eq!(consoles(games.path()), pairs(&expected));
    }

    #[test]
    fn a_folder_nobody_knows_is_a_question() {
        let games = tree(&["psx/Voyage.chd", "Shelf/Orbit.bin"]);
        assert_eq!(consoles(games.path()), pairs(&[("Shelf", "?"), ("psx", "psx")]));
    }

    /// PICO-8 on some handhelds, Sega Pico on Batocera.
    #[test]
    fn a_name_that_means_different_consoles_is_a_question() {
        let games = tree(&["pico/Orbit.zip", "psx/Voyage.chd"]);
        assert_eq!(consoles(games.path()), pairs(&[("pico", "?"), ("psx", "psx")]));
    }

    /// `ngc` is Neo Geo Pocket Color for Lemuroid and GameCube for many people. `gcn`, `master` and
    /// `vita` are names of launchers that the app never recognises.
    #[test]
    fn a_name_that_only_a_launcher_without_a_sign_uses_is_a_question() {
        let games = tree(&["gba/Orbit.gba", "nes/Kite.nes", "ngc/Voyage.iso"]);
        let expected = [("gba", "gba"), ("nes", "nes"), ("ngc", "?")];
        assert_eq!(consoles(games.path()), pairs(&expected));
        let games = tree(&["gcn/A.iso", "master/B.bin", "snes/C.sfc", "vita/D.bin"]);
        let expected = [("gcn", "?"), ("master", "?"), ("snes", "snes"), ("vita", "?")];
        assert_eq!(consoles(games.path()), pairs(&expected));
    }

    #[test]
    fn layout_b_gives_its_folders_without_a_console() {
        let temp = tempfile::tempdir().unwrap();
        fixtures::layout_b(temp.path());
        let expected = [("Prints", "?"), ("Shelf", "?"), ("Spare", "?")];
        assert_eq!(consoles(temp.path()), pairs(&expected));
        let shelf = consoles(&temp.path().join("Shelf"));
        assert_eq!(shelf, pairs(&[("Shelf", "?")]), "the disc folders belong to the game");
    }

    #[test]
    fn a_flat_folder_is_left_for_its_content_to_decide() {
        let temp = tree(&["Mix/Voyage.gba", "Mix/Tide.sfc", "Mix/Orbit.nes", "Mix/psx/Sea.chd"]);
        let expected = [("Mix", "?"), ("psx", "psx")];
        assert_eq!(consoles(&temp.path().join("Mix")), pairs(&expected));
    }

    #[test]
    fn a_single_console_folder_is_one_console() {
        let temp = tree(&["Games/psx/Sea/Voyage.chd", "Games/psx/Land/Voyage.chd"]);
        assert_eq!(consoles(&temp.path().join("Games/psx")), pairs(&[("psx", "psx")]));
    }

    #[test]
    fn consoles_below_a_maker_are_found() {
        let games = tree(&["Sony/PS1/Voyage.chd", "Sony/Extras/Orbit.bin", "snes/Tide.sfc"]);
        let expected = [("Sony/Extras", "?"), ("Sony/PS1", "psx"), ("snes", "snes")];
        assert_eq!(consoles(games.path()), pairs(&expected));
    }

    #[test]
    fn a_bios_folder_is_not_a_console() {
        let games = tree(&["psx/Voyage.chd", "BIOS/orbit.bin"]);
        let found = detect(games.path()).remove(0);
        let library = read(&found).unwrap();
        assert_eq!(library.systems.len(), 1);
        assert_eq!(library.system_paths, [games.path().join("BIOS")]);
    }

    #[test]
    fn empty_folders_of_es_de_are_left_out() {
        let games =
            tree(&["systems.txt", "psx/systeminfo.txt", "psx/Voyage.chd", "nes/systeminfo.txt"]);
        let found = detect(games.path()).remove(0);
        assert_eq!(found.product, "es-de-roms");
        let systems = read(&found).unwrap().systems;
        let folders: Vec<&str> = systems.iter().map(|s| s.folder.as_str()).collect();
        assert_eq!(folders, ["psx"]);
    }

    #[cfg(unix)]
    #[test]
    fn links_neither_repeat_a_console_nor_loop() {
        let games = tree(&["megadrive/Orbit.md", "Sega/readme.txt"]);
        let link = |to: &str, from: &str| {
            std::os::unix::fs::symlink(games.path().join(to), games.path().join(from)).unwrap();
        };
        link("megadrive", "Sega/genesis");
        link("", "Sega/again");
        let found = consoles(games.path());
        assert_eq!(found.iter().filter(|(_, system)| system == "megadrive").count(), 1);
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let found = Found { root: "/nowhere/at/all".into(), ..Found::default() };
        assert!(matches!(read(&found), Err(ReadError::Unreadable { .. })));
    }
}
