use std::path::PathBuf;

use super::*;

/// Invented lists, built into a database by the real builder.
pub(super) fn database(folder: &Path) -> PathBuf {
    let write = |file: &str, text: &str| {
        let path = folder.join("lists").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "no-intro/snes.dat",
        &dat(
            "Nintendo - Super Nintendo Entertainment System",
            &[
                game("Star Hopper (Europe)", "", &[rom("a.sfc", 100, 1, 'a')]),
                game("Moon Racer 2 (USA)", "", &[rom("b.sfc", 200, 2, 'b')]),
                game("Twin Alpha (Japan)", "", &[rom("c.sfc", 300, 3, 'c')]),
                game("Twin Beta (Japan)", "", &[rom("d.sfc", 300, 3, 'd')]),
                game(
                    "Broken One (USA)",
                    "",
                    &[rom("e.sfc", 10, 5, 'e').replace("/>", " status=\"baddump\"/>")],
                ),
            ],
        ),
    );
    write(
        "redump/psx.dat",
        &dat(
            "Sony - PlayStation",
            &[
                game(
                    "Comet Quest (Europe) (Rev 1)",
                    "SLES 00001",
                    &[
                        rom("x.cue", 80, 10, '0'),
                        rom("x (Track 1).bin", 5000, 11, '1'),
                        rom("x (Track 2).bin", 300, 12, '2'),
                    ],
                ),
                game(
                    "Comet Sampler (Europe)",
                    "SLES-00002",
                    &[rom("y (Track 1).bin", 6000, 13, '3'), rom("y (Track 2).bin", 300, 12, '2')],
                ),
                game("Nebula (USA)", "SLUS-00003", &[rom("n.bin", 1, 20, '4')]),
                game("Nebula (USA) (Rev 1)", "SLUS-00003", &[rom("n1.bin", 1, 21, '5')]),
            ],
        ),
    );
    write(
        "retool/Sony - PlayStation (Redump).json",
        r#"{"description": {"name": "Sony - PlayStation (Redump)"},
        "variants": [{"group": "Comet Quest", "titles": [{"searchTerm": "Comet Sampler"}]}]}"#,
    );
    let output = folder.join("games.sqlite");
    gamedb::build(&folder.join("lists"), &output).unwrap();
    output
}

fn dat(name: &str, games: &[String]) -> String {
    format!(
        "<datafile><header><name>{name}</name><version>v7</version></header>{}</datafile>",
        games.concat()
    )
}

fn game(name: &str, serial: &str, roms: &[String]) -> String {
    format!("<game name=\"{name}\"><serial>{serial}</serial>{}</game>", roms.concat())
}

fn rom(name: &str, size: u64, crc: u32, sha: char) -> String {
    let sha1 = sha.to_string().repeat(40);
    format!("<rom name=\"{name}\" size=\"{size}\" crc=\"{crc:08x}\" sha1=\"{sha1}\"/>")
}

fn print(size: u64, crc: u32, sha: Option<char>) -> Fingerprint {
    Fingerprint {
        size: Some(size),
        crc32: Some(format!("{crc:08x}")),
        md5: None,
        sha1: sha.map(|c| c.to_string().repeat(40)),
    }
}

fn open() -> (tempfile::TempDir, Reference) {
    let folder = tempfile::tempdir().unwrap();
    let reference = Reference::open(&database(folder.path())).unwrap();
    (folder, reference)
}

#[test]
fn a_known_hash_gives_title_region_console_and_list_whatever_the_file_is_called() {
    let (_folder, reference) = open();
    // The raw form has a header and is unknown, the second form is the content.
    let forms = [print(612, 99, Some('9')), print(100, 1, Some('a'))];
    let found = reference.file(Some("snes"), &forms).unwrap().unwrap();
    assert_eq!((found.title.as_str(), found.region.as_deref()), ("Star Hopper", Some("Europe")));
    assert_eq!((found.system.as_str(), found.by, found.verified), ("snes", Evidence::Sha1, true));
    assert_eq!((found.source.as_str(), found.version.as_str()), ("no-intro", "v7"));
    assert_eq!(found.entry, "Star Hopper (Europe)");
    let other_console = reference.file(Some("nes"), &forms).unwrap().unwrap();
    assert_eq!(other_console.system, "snes");
}

#[test]
fn entries_that_share_a_crc32_but_not_a_sha1_are_not_merged() {
    let (_folder, reference) = open();
    let beta = reference.file(None, &[print(300, 3, Some('d'))]).unwrap().unwrap();
    assert_eq!(beta.title, "Twin Beta");
    assert_eq!(reference.file(None, &[print(300, 3, None)]).unwrap(), None);
    assert_eq!(reference.file(None, &[print(300, 3, Some('f'))]).unwrap(), None);
    let by_crc = reference.file(None, &[print(100, 1, None)]).unwrap().unwrap();
    assert_eq!((by_crc.by, by_crc.title.as_str()), (Evidence::Crc32, "Star Hopper"));
    assert_eq!(reference.file(None, &[print(101, 1, None)]).unwrap(), None);
}

#[test]
fn a_known_bad_dump_is_named_but_not_verified() {
    let (_folder, reference) = open();
    let found = reference.file(None, &[print(10, 5, Some('e'))]).unwrap().unwrap();
    assert!(!found.verified);
}

#[test]
fn a_disc_is_matched_by_its_tracks_without_the_cue() {
    let (_folder, reference) = open();
    let tracks = [print(5000, 11, Some('1')), print(300, 12, Some('2'))];
    let found = reference.disc(Some("psx"), &tracks, None).unwrap().unwrap();
    assert_eq!((found.title.as_str(), found.revision.as_deref()), ("Comet Quest", Some("Rev 1")));
    assert!(found.verified);
    // A changed audio track still names the disc, but it is not a known copy.
    let changed = [print(5000, 11, Some('1')), print(300, 77, Some('7'))];
    assert!(!reference.disc(Some("psx"), &changed, None).unwrap().unwrap().verified);
    assert!(!reference.disc(Some("psx"), &tracks[..1], None).unwrap().unwrap().verified);
    // A track that two discs share says nothing when the data track is unknown.
    let shared = [print(9999, 88, Some('8')), print(300, 12, Some('2'))];
    assert_eq!(reference.disc(Some("psx"), &shared, None).unwrap(), None);
}

#[test]
fn an_unknown_disc_is_matched_by_its_serial_and_never_verified() {
    let (_folder, reference) = open();
    let found = reference.disc(Some("psx"), &[], Some("sles-00001")).unwrap().unwrap();
    assert_eq!(
        (found.title.as_str(), found.by, found.verified),
        ("Comet Quest", Evidence::Serial, false)
    );
    let revisions = reference.disc(Some("psx"), &[], Some("SLUS 00003")).unwrap().unwrap();
    assert_eq!((revisions.title.as_str(), revisions.revision), ("Nebula", None));
    assert_eq!(reference.disc(Some("saturn"), &[], Some("SLES-00001")).unwrap(), None);
}

#[test]
fn a_clone_list_makes_other_titles_editions_of_one_game() {
    let (_folder, reference) = open();
    let sampler = reference.name("psx", "Comet Sampler (Europe)").unwrap().unwrap();
    assert_eq!(sampler.parent, "Comet Quest");
}

#[test]
fn a_known_name_with_unknown_content_is_suggested_and_not_verified() {
    let (_folder, reference) = open();
    let found = reference.name("snes", "star hopper (europe)").unwrap().unwrap();
    assert_eq!((found.by, found.verified), (Evidence::Name, false));
    assert_eq!(reference.name("psx", "Star Hopper (Europe)").unwrap(), None);
    assert_eq!(reference.name("snes", "Star Hopper").unwrap(), None);
}

#[test]
fn a_similar_name_is_offered_with_a_score_and_numbers_must_agree() {
    let (_folder, reference) = open();
    let found = reference.similar("snes", "Star Hoper (Fan Translation)").unwrap();
    assert_eq!(found[0].0.title, "Star Hopper");
    assert!(found[0].1 > 0.75 && found[0].1 < 1.0 && !found[0].0.verified);
    assert_eq!(reference.similar("snes", "Star Hopper").unwrap()[0].1, 1.0);
    assert!(reference.similar("snes", "Moon Racer 3").unwrap().is_empty());
    assert!(reference.similar("snes", "Completely Different").unwrap().is_empty());
}

#[test]
fn without_a_database_every_lookup_answers_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let reference = Reference::open(&folder.path().join("none.sqlite")).unwrap();
    assert!(!reference.is_available());
    assert_eq!(reference.file(None, &[print(100, 1, Some('a'))]).unwrap(), None);
    assert_eq!(reference.disc(None, &[], Some("SLES-00001")).unwrap(), None);
    assert_eq!(reference.name("snes", "Star Hopper (Europe)").unwrap(), None);
    assert!(reference.similar("snes", "Star Hopper").unwrap().is_empty());
    assert!(reference.lists().unwrap().is_empty());
}

#[test]
fn a_file_that_is_not_a_game_database_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("x.sqlite");
    std::fs::write(&path, b"not a database").unwrap();
    assert!(Reference::open(&path).is_err());
    rusqlite::Connection::open(folder.path().join("empty.sqlite"))
        .unwrap()
        .execute_batch("CREATE TABLE a (b)")
        .unwrap();
    assert!(Reference::open(&folder.path().join("empty.sqlite")).is_err());
}
