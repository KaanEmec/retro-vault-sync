use super::*;
use fixtures::screenscraper::{GAME, NOT_A_GAME, SYSTEMS};

fn orbit(regions: &[&str]) -> Game {
    game(GAME.as_bytes(), regions).unwrap().unwrap()
}

fn chosen(game: &Game) -> Vec<(MediaType, String)> {
    game.media.iter().map(|media| (media.kind, media.asked())).collect()
}

#[test]
fn screenscraper_gives_a_games_details_in_its_own_region_and_in_english() {
    let game = orbit(&region_codes("USA"));
    assert_eq!(game.id, "90001");
    let rom = Rom {
        crc: Some("1a2b3c4d".into()),
        md5: None,
        sha1: Some("5c1f0a6e2b9d4c7a8e3f1b0d9c6a5e4f3b2a1c0d".into()),
    };
    assert_eq!(game.rom, rom);
    let field = |field| game.fields.get(&field).map(String::as_str);
    assert_eq!(field(Field::Title), Some("Orbit: Lost Signal"));
    assert_eq!(field(Field::Description), Some("A lost ship looks for home.\nIt has two endings."));
    assert_eq!(field(Field::Developer), Some("Homebrew Collective"));
    assert_eq!(field(Field::Publisher), Some("Invented Soft"));
    assert_eq!(field(Field::Genre), Some("Shooter; Space"));
    assert_eq!(field(Field::Players), Some("1-2"));
    assert_eq!(field(Field::ReleaseDate), Some("1994-03-01"));
    // A note out of 20 is a rating from 0 to 1, and the site's own text stays beside it.
    assert_eq!(field(Field::Rating), Some("0.8"));
    assert_eq!(game.raw.get(&Field::Rating).map(String::as_str), Some("16"));
    assert!(!game.raw.contains_key(&Field::Players));

    // A Japanese game gets its own title and date.
    let japanese = orbit(&region_codes("Japan"));
    assert_eq!(japanese.fields[&Field::Title], "Orbit Gaiden");
    assert_eq!(japanese.fields[&Field::ReleaseDate], "1993");
    // Without a region of its own, the world, then the USA, then the site's neutral name.
    assert_eq!(orbit(&[]).fields[&Field::Title], "Orbit: Lost Signal");
}

#[test]
fn screenscraper_media_types_and_regions_become_the_vaults() {
    let usa = orbit(&region_codes("USA"));
    let expected = [
        (MediaType::Cover, "box-2D(us)"),
        (MediaType::Screenshot, "ss(wor)"),
        // The game's own region comes before a wheel in high definition.
        (MediaType::Logo, "wheel(us)"),
        (MediaType::Fanart, "fanart"),
        (MediaType::Manual, "manuel(us)"),
    ];
    assert_eq!(chosen(&usa), expected.map(|(kind, asked)| (kind, asked.to_string())));
    // The side of a box, a Steam grid and the cover of one rom have no place, or show another.
    assert!(usa.media.iter().all(|media| media.code != "box-2D-side" && media.code != "steamgrid"));

    let europe = orbit(&region_codes("Europe; Japan"));
    assert_eq!(chosen(&europe)[0], (MediaType::Cover, "box-2D(eu)".into()));
    assert_eq!(chosen(&europe)[2], (MediaType::Logo, "wheel-hd(eu)".into()));
    let japan = orbit(&region_codes("Japan"));
    assert_eq!(chosen(&japan)[0], (MediaType::Cover, "box-2D(jp)".into()));
    // Without a region of its own, the USA comes before Europe and Japan.
    assert_eq!(chosen(&orbit(&[]))[0], (MediaType::Cover, "box-2D(us)".into()));

    for (code, kind) in [
        ("box-2D-back", MediaType::BackCover),
        ("box-3D", MediaType::Box3d),
        ("support-2D", MediaType::PhysicalMedia),
        ("sstitle", MediaType::TitleScreen),
        ("screenmarquee", MediaType::Marquee),
        ("mixrbv2", MediaType::Mix),
        ("bezel-16-9", MediaType::Bezel),
        ("maps", MediaType::Map),
        ("video-normalized", MediaType::Video),
        ("steamgrid", MediaType::Other),
        ("a-type-from-next-year", MediaType::Other),
    ] {
        assert_eq!(media_type(code), kind, "{code}");
    }
    assert_eq!(region_codes("USA; Europe; Atlantis"), ["us", "eu"]);
    assert_eq!(
        (region_name("sp"), region_name("ss"), region_name("cus")),
        (Some("Spain"), None, None)
    );
}

#[test]
fn screenscraper_placeholder_for_a_file_that_is_no_game_is_no_game() {
    assert_eq!(game(NOT_A_GAME.as_bytes(), &[]), Ok(None));
    let renamed = NOT_A_GAME.replace("\"true\"", "\"false\"");
    assert_eq!(game(renamed.as_bytes(), &[]), Ok(None));
    assert!(game(b"{\"response\": {}}", &[]).is_err());
    assert!(game(b"Erreur : Rom/Iso/Dossier non trouvee !", &[]).is_err());
}

#[test]
fn screenscraper_answers_with_stray_backslashes_are_repaired() {
    let broken = GAME.replace("A lost ship looks for home.", "A lost ship\\ looks for C:\\home.");
    assert!(serde_json::from_str::<Value>(&broken).is_err());
    let game = game(broken.as_bytes(), &[]).unwrap().unwrap();
    let description = &game.fields[&Field::Description];
    assert!(description.starts_with("A lost ship\\ looks for C:\\home.\n"), "{description}");
}

#[test]
fn screenscraper_answers_say_the_persons_limits() {
    let account = account(GAME.as_bytes()).unwrap();
    let expected = Account {
        per_minute: Some(240),
        per_day: Some(20000),
        today: Some(120),
        unknown_per_day: Some(2000),
        unknown_today: Some(3),
    };
    assert_eq!(account, expected);
    assert!(!account.is_used_up());
    assert!(Account { today: Some(20000), ..expected.clone() }.is_used_up());
    assert!(Account { unknown_today: Some(2000), ..expected.clone() }.is_used_up());
    assert!(!Account { per_day: Some(0), today: Some(5), ..expected }.is_used_up());
    assert_eq!(super::account(NOT_A_GAME.as_bytes()), None);
}

#[test]
fn screenscraper_console_list_gives_its_ids() {
    assert_eq!(systems(SYSTEMS.as_bytes()).unwrap(), ["1", "3", "4", "9"]);
    assert!(systems(GAME.as_bytes()).is_err());
}
