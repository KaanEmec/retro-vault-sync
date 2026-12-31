use super::*;

fn list() -> List {
    List::new(read_list(fixtures::THUMBNAIL_LIST))
}

#[test]
fn libretro_thumbnails_read_the_pictures_that_a_folder_lists() {
    let names = read_list(fixtures::THUMBNAIL_LIST);
    assert_eq!(
        names,
        [
            "Café Rally (France)",
            "Comet Courier, The - Night Run (Europe)",
            "Glider (EU) (Rev 1)",
            "Glider (Netherlands, Belgium)",
            "Moon Harbour (USA)",
            "Orbit Racer (Europe)",
            "Orbit Racer (Japan) (Beta)",
            "Orbit Racer (USA)",
            "Otter's Den (USA)",
            "Star Otter _ Friends (USA, Europe)",
            "Tidal Drift (USA)",
            "Tidal Drift (USA) (Rev 1)",
        ]
    );
    // Single quotes, a whole address and a query lead to the same names.
    let page = "<a href='/Sega%20-%20Saturn/Named_Snaps/Orbit%20Racer%20(USA).png?x=1'>x</a>\
                <a href=\"Orbit%20Racer%20(USA).png\">x</a><a href=other.png>y</a>\
                <a href=\"..%2F..%2Fescape.png\">z</a><a href=\"a%5Cb.png\">z</a>\
                <a href=\"Bell%07%20(USA).png\">z</a><a href=\"Tab%09(USA).png\">z</a>";
    assert_eq!(read_list(page), ["Orbit Racer (USA)"]);
}

#[test]
fn libretro_thumbnails_replace_the_characters_that_names_of_files_cannot_hold() {
    assert_eq!(thumbnail_name(r#"A&B*C/D:E`F"G<H>I?J\K|L (USA)"#), "A_B_C_D_E_F_G_H_I_J_K_L (USA)");
    assert_eq!(thumbnail_name("Otter's Den (USA)"), "Otter's Den (USA)");
}

#[test]
fn libretro_thumbnails_find_a_game_by_its_whole_name_first() {
    let list = list();
    assert_eq!(list.find("Orbit Racer (Europe)"), Some(("Orbit Racer (Europe)", Found::Name)));
    assert_eq!(
        list.find("Tidal Drift (USA) (Rev 1)"),
        Some(("Tidal Drift (USA) (Rev 1)", Found::Name))
    );
    // As the database writes it, before the characters are replaced.
    let friends = "Star Otter & Friends (USA, Europe)";
    assert_eq!(list.find(friends), Some(("Star Otter _ Friends (USA, Europe)", Found::Name)));
    assert_eq!(list.find("Café Rally (France)"), Some(("Café Rally (France)", Found::Name)));
}

#[test]
fn libretro_thumbnails_find_a_game_by_its_title_only_as_such() {
    let list = list();
    // A beta, prototype, demo or sample last, then its own region, then the fewest other tags.
    assert_eq!(list.find("Orbit Racer (Japan)"), Some(("Orbit Racer (Europe)", Found::Title)));
    assert_eq!(list.find("Glider (Japan)"), Some(("Glider (Netherlands, Belgium)", Found::Title)));
    let only = List::new(vec!["Kite (Japan) (Proto)".into(), "Kite (Japan) (Demo)".into()]);
    assert_eq!(only.find("Kite (USA)"), Some(("Kite (Japan) (Demo)", Found::Title)));
    assert_eq!(list.find("Orbit Racer (USA) (Rev 2)"), Some(("Orbit Racer (USA)", Found::Title)));
    // Without one, the first of those with the fewest tags.
    assert_eq!(list.find("Orbit Racer (Brazil)"), Some(("Orbit Racer (Europe)", Found::Title)));
    assert_eq!(list.find("Tidal Drift (Europe)"), Some(("Tidal Drift (USA)", Found::Title)));
    // A file name without tags, an article in front, punctuation and case.
    assert_eq!(list.find("orbit racer"), Some(("Orbit Racer (Europe)", Found::Title)));
    let courier = "The Comet Courier: Night Run";
    let found = Some(("Comet Courier, The - Night Run (Europe)", Found::Title));
    assert_eq!(list.find(courier), found);
    assert_eq!(
        list.find("Star Otter & Friends"),
        Some(("Star Otter _ Friends (USA, Europe)", Found::Title))
    );
}

#[test]
fn libretro_thumbnails_find_nothing_for_another_title() {
    let list = list();
    assert_eq!(list.find("Orbit Racer II (USA)"), None);
    assert_eq!(list.find("Moon (USA)"), None);
    assert_eq!(list.find("(USA)"), None);
    assert_eq!(list.find(""), None);
    assert_eq!(List::default().find("Orbit Racer (USA)"), None);
}
