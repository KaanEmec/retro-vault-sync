use super::FileSystem::*;
use super::*;

fn open(path: &str) -> Planned {
    Planned { path: path.into(), locked: false }
}

fn locked(path: &str) -> Planned {
    Planned { path: path.into(), locked: true }
}

fn one(path: &str, rules: &[FileSystem]) -> String {
    plan(&[open(path)], rules).paths.remove(0)
}

#[test]
fn characters_the_drive_forbids_become_underscores() {
    let names = plan(&[open("ROMs/gba/Moss Kart: Turbo?.gba")], &[ExFat]);
    assert_eq!(names.paths, ["ROMs/gba/Moss Kart_ Turbo_.gba"]);
}

#[test]
fn every_character_android_replaces_is_replaced() {
    let all = "a\"b*c:d<e>f?g\\h|i\u{1}j\u{1f}k\u{7f}l.gb";
    assert_eq!(one(all, &[Android]), "a_b_c_d_e_f_g_h_i_j_k_l.gb");
}

#[test]
fn a_linux_drive_keeps_what_it_can_hold() {
    assert_eq!(one("gb/What: now?.gb", &[Ext4]), "gb/What: now?.gb");
    assert_eq!(one("gb/What: now?.gb", &[Apfs]), "gb/What: now?.gb");
    assert_eq!(one("gb/What: now?.gb", &[Ext4, Android]), "gb/What_ now_.gb");
}

#[test]
fn a_device_name_gets_a_safe_name_on_windows_drives() {
    for rules in [Fat32, ExFat, Ntfs] {
        assert_eq!(one("nes/CON.nes", &[rules]), "nes/CON_.nes");
    }
    assert_eq!(one("aux/Lpt1.tar.gz", &[Ntfs]), "aux_/Lpt1_.tar.gz");
    assert_eq!(one("nes/com¹", &[Fat32]), "nes/com¹_");
    assert_eq!(one("nes/Contra.nes", &[Fat32]), "nes/Contra.nes");
    assert_eq!(one("nes/COM10.nes", &[Fat32]), "nes/COM10.nes");
    assert_eq!(one("nes/CON.nes", &[Ext4]), "nes/CON.nes");
}

#[test]
fn trailing_dots_and_spaces_are_removed_on_windows_drives() {
    assert_eq!(one("Sea. /Orbit . .", &[Ntfs]), "Sea/Orbit");
    assert_eq!(one("...", &[ExFat]), "_");
}

#[test]
fn a_path_cannot_leave_the_export_root() {
    assert_eq!(one("/../Orbit.gb", &[Ext4]), "_/_/Orbit.gb");
}

#[test]
fn a_long_japanese_title_fits_into_255_bytes_and_keeps_its_disc_number() {
    let title = format!("{} (Disc 2).chd", "星".repeat(90));
    for rules in [Fat32, ExFat, Apfs, Ext4, Android] {
        let name = one(&title, &[rules]);
        assert!(name.len() <= 255, "{rules:?}: {}", name.len());
        assert!(name.ends_with("(Disc 2).chd"), "{name}");
    }
    assert_eq!(one(&title, &[Ntfs]), title);
}

#[test]
fn game_and_picture_with_a_long_stem_are_cut_alike() {
    let stem = "x".repeat(300);
    let names = plan(&[open(&format!("{stem}.gb")), open(&format!("Imgs/{stem}.png"))], &[Fat32]);
    let game = names.paths[0].strip_suffix(".gb").unwrap();
    assert_eq!(names.paths[1], format!("Imgs/{game}.png"));
}

#[test]
fn names_that_differ_only_in_case_clash_on_fat32() {
    let files = [open("gba/Orbit.gba"), open("gba/orbit.gba")];
    assert_eq!(plan(&files, &[Fat32]).clashes, [vec![0, 1]]);
    assert!(plan(&files, &[Ext4]).clashes.is_empty());
}

#[test]
fn two_spellings_of_one_accented_name_clash() {
    let files = [open("\u{c9}toile.sfc"), open("E\u{301}toile.sfc")];
    assert_eq!(plan(&files, &[Apfs]).clashes, [vec![0, 1]]);
    assert!(plan(&files, &[Ext4]).clashes.is_empty());
}

#[test]
fn names_that_become_equal_after_cleaning_clash() {
    let files = [open("art/A:B.png"), open("art/A?B.png")];
    assert_eq!(plan(&files, &[Fat32]).clashes, [vec![0, 1]]);
}

#[test]
fn a_second_game_that_differs_only_in_case_from_a_cleaned_name_clashes() {
    let files = [open("ROMs/gba/Moss Kart: Turbo?.gba"), open("ROMs/gba/moss kart_ turbo_.gba")];
    assert_eq!(plan(&files, &[ExFat, Android]).clashes, [vec![0, 1]]);
}

#[test]
fn a_file_where_a_folder_is_needed_clashes() {
    let files = [open("psx/Voyage"), open("psx/Voyage/disc.bin"), open("psx/Voyage-2")];
    assert_eq!(plan(&files, &[Ext4]).clashes, [vec![0, 1]]);
}

#[test]
fn one_folder_is_spelled_one_way() {
    let names = plan(&[open("Sea/a.bin"), open("sea/b.bin")], &[ExFat]);
    assert_eq!(names.paths, ["Sea/a.bin", "Sea/b.bin"]);
}

#[test]
fn arcade_scummvm_and_msu1_names_never_change() {
    let files = [
        open("snes/quest/other.txt"),
        locked("snes/Quest/Quest.sfc"),
        locked("snes/Quest/Quest.msu"),
        locked("snes/Quest/Quest-1.pcm"),
        locked("arcade/CON.zip"),
    ];
    let names = plan(&files, &[Fat32]);
    for (file, path) in files.iter().zip(&names.paths).skip(1) {
        assert_eq!(path, &file.path);
    }
    // The other file follows the locked folder, and a name the drive can't hold is said.
    assert_eq!(names.paths[0], "snes/Quest/other.txt");
    assert_eq!(names.refused, [4]);
}

#[test]
fn pictures_named_after_a_steam_title_keep_their_names() {
    // Steam ROM Manager finds a picture by the title, so its name must not change.
    let long = format!("{} (Disc 1)", "Moss ".repeat(60));
    for given in ["Con", "aux.Moss", "LPT1", "Moss: \"Night\" <2>?", &long, "Otter. "] {
        let name = format!("tall/{}.png", formats::steam_srm::title(given));
        assert_eq!(one(&name, &[Fat32, ExFat, Ntfs, Android]), name, "{given}");
    }
}
