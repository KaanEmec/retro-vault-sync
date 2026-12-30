use super::*;
use fixtures::{Snapshot, bytes, layout_a, tree, write, zip};
use std::sync::atomic::{AtomicUsize, Ordering};

fn paths(scan: &Scan) -> Vec<&str> {
    scan.files.iter().map(|file| file.path.as_str()).collect()
}

/// `(code, path relative to the root)` of every note.
fn notes<'a>(scan: &'a Scan) -> Vec<(&'a str, &'a str)> {
    let relative = |note: &'a Note| note.path.as_ref().unwrap().strip_prefix(&scan.root).unwrap();
    let mut notes: Vec<_> = scan
        .notes
        .iter()
        .map(|note| (note.code.as_str(), relative(note).to_str().unwrap()))
        .collect();
    notes.sort();
    notes
}

#[test]
fn a_scan_leaves_the_source_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    layout_a(dir.path());
    write(dir.path(), "ROMs/nes/Orbit.zip", &zip(&[("Orbit.nes", b"orbit")]));
    let before = Snapshot::take(dir.path());
    let scan = scan(dir.path(), &()).unwrap();
    assert!(scan.complete);
    assert_eq!(scan.files.len(), 10);
    assert!(scan.notes.is_empty());
    assert!(before.diff(&Snapshot::take(dir.path())).is_empty());
}

#[test]
fn leftovers_and_launcher_caches_are_not_listed() {
    let dir = tempfile::tempdir().unwrap();
    for path in [
        "GBA/._Orbit.gba",
        "GBA/.DS_Store",
        "GBA/GBA_cache6.db",
        "GBA/Thumbs.db",
        "System Volume Information/x",
        "__MACOSX/GBA/Orbit.gba",
        "GBA/Orbit.gba",
        "GBA/my_cache.db",
        "PS/.multi-disc/Voyage (Disc 1).chd",
    ] {
        write(dir.path(), path, b"x");
    }
    let scan = scan(dir.path(), &()).unwrap();
    assert_eq!(
        paths(&scan),
        ["GBA/Orbit.gba", "GBA/my_cache.db", "PS/.multi-disc/Voyage (Disc 1).chd"]
    );
}

#[test]
fn key_files_are_named_but_their_content_appears_nowhere() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "switch/prod.keys", b"master = feedface");
    write(dir.path(), "psx/Orbit.chd.keys", b"button layout");
    let scan = scan(dir.path(), &()).unwrap();
    assert_eq!(paths(&scan), ["psx/Orbit.chd.keys"]);
    assert_eq!(notes(&scan), [("key-file", "switch/prod.keys")]);
    assert!(!format!("{scan:?}").contains("feedface"));
}

#[test]
fn the_keys_of_cemu_stay_and_a_text_about_keys_comes_along() {
    let dir = tempfile::tempdir().unwrap();
    let invented = b"# invented\r\n  00112233445566778899AABBCCDDEEFF # Orbit [EU]\r\n";
    write(dir.path(), "cemu/Keys.txt", invented);
    write(dir.path(), "dos/Orbit/KEYS.TXT", b"F1 opens the help.\nabc turns left.\n");
    let scan = scan(dir.path(), &()).unwrap();
    assert_eq!(paths(&scan), ["dos/Orbit/KEYS.TXT"]);
    assert_eq!(notes(&scan), [("key-file", "cemu/Keys.txt")]);
    assert!(!format!("{scan:?}").contains("00112233"));
}

#[test]
fn paths_with_extra_dots_and_slashes_are_the_same_path() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a/b/Orbit.nes", b"x");
    let odd = dir.path().join(".").join("a").join(".").join("b");
    let odd = PathBuf::from(format!("{}//", odd.display()));
    assert_eq!(scan(&odd, &()).unwrap().root, dir.path().join("a").join("b"));

    assert_eq!(resolve("", "./a//b").as_deref(), Some("a/b"));
    assert_eq!(resolve("a", "./b").as_deref(), Some("a/b"));
    assert_eq!(resolve("a/c", "../b").as_deref(), Some("a/b"));
    assert_eq!(resolve("a", "../../b"), None);
}

#[test]
fn a_missing_source_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(scan(&dir.path().join("gone"), &()), Err(Error::Io { .. })));
}

#[test]
fn archive_contents_are_listed_without_unpacking() {
    let dir = tempfile::tempdir().unwrap();
    let game = bytes(1, 5000);
    write(
        dir.path(),
        "Orbit.zip",
        &zip(&[("docs/", b""), ("docs/readme.txt", b"hi"), ("Orbit.nes", &game)]),
    );
    let mut writer = sevenz_rust2::ArchiveWriter::create(dir.path().join("Orbit.7z")).unwrap();
    let entry = sevenz_rust2::ArchiveEntry::new_file("Orbit.nes");
    writer.push_archive_entry(entry, Some(&game[..])).unwrap();
    writer.finish().unwrap();

    let scan = scan(dir.path(), &()).unwrap();
    let crc32 = Some(crc32fast::hash(&game));
    let listed = |path| {
        let members = scan.find(path).unwrap().members.as_ref().unwrap();
        members.iter().map(|m| (m.name.as_str(), m.size, m.crc32)).collect::<Vec<_>>()
    };
    assert_eq!(listed("Orbit.7z"), [("Orbit.nes", 5000, crc32)]);
    let readme = ("docs/readme.txt", 2, Some(crc32fast::hash(b"hi")));
    assert_eq!(listed("Orbit.zip"), [readme, ("Orbit.nes", 5000, crc32)]);
}

#[test]
fn unsafe_and_broken_archives_are_kept_closed() {
    let dir = tempfile::tempdir().unwrap();
    let deep = "a/".repeat(100) + "Orbit.nes";
    let good = zip(&[("Orbit.nes", b"orbit")]);
    // The size field of the only entry in the table of contents.
    let mut bomb = good.clone();
    let table = bomb.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    let huge = (1u64 << 60).to_le_bytes();
    bomb[table + 24..table + 28].fill(0xFF);
    bomb[table + 30] = 12;
    let name_end = table + 46 + "Orbit.nes".len();
    bomb.splice(name_end..name_end, [&[1, 0, 8, 0][..], &huge].concat());
    let end = bomb.len() - 22;
    bomb[end + 12] += 12;

    let archives: &[(&str, &[u8])] = &[
        ("absolute.zip", &zip(&[("/etc/orbit", b"x")])),
        ("bomb.zip", &bomb),
        ("cut.zip", &good[..good.len() - 10]),
        ("deep.zip", &zip(&[(&deep, b"x")])),
        ("drive.zip", &zip(&[("C:\\orbit", b"x")])),
        ("empty.7z", b""),
        ("twice.zip", &zip(&[("Orbit.nes", b"1"), ("Orbit.nes", b"2")])),
        ("up.zip", &zip(&[("../Orbit.nes", b"x")])),
        ("up2.zip", &zip(&[("a\\..\\..\\Orbit.nes", b"x")])),
    ];
    tree(dir.path(), archives);
    let scan = scan(dir.path(), &()).unwrap();
    // Listed as files, never as archives.
    assert_eq!(scan.files.len(), archives.len());
    assert!(scan.files.iter().all(|file| file.members.is_none()));
    let expected: Vec<_> = archives.iter().map(|(path, _)| ("unsafe-archive", *path)).collect();
    assert_eq!(notes(&scan), expected);
    assert!(scan.notes.iter().any(|n| n.text.contains("not believable")), "{:?}", scan.notes);
}

/// Goes on writing the first file that was listed.
struct Download<'a>(&'a Path, AtomicUsize);

impl Progress for Download<'_> {
    fn report(&self, _: &str, listed: u64, _: u64, current: &str) {
        if listed == 0 {
            self.1.store(usize::from(current == "b.iso"), Ordering::Relaxed);
        } else {
            let first = ["a.iso", "b.iso"][self.1.load(Ordering::Relaxed)];
            fs::write(self.0.join(first), b"more than before").unwrap();
        }
    }
}

#[test]
fn a_file_that_changes_during_the_scan_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.iso", b"x");
    write(dir.path(), "b.iso", b"x");
    let scan = scan(dir.path(), &Download(dir.path(), AtomicUsize::new(0))).unwrap();
    assert_eq!(scan.notes.len(), 1);
    assert_eq!(scan.notes[0].code, "changed");
}

struct StopAfter(usize, AtomicUsize);

impl Progress for StopAfter {
    fn cancelled(&self) -> bool {
        self.1.fetch_add(1, Ordering::Relaxed) >= self.0
    }
}

#[cfg(unix)]
mod links {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn a_link_loop_ends_and_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "psx/Sea/Orbit.chd", b"x");
        write(dir.path(), "snes/Orbit.sfc", b"x");
        symlink(dir.path(), dir.path().join("psx/Sea/again")).unwrap();
        let scan = scan(dir.path(), &()).unwrap();
        assert_eq!(paths(&scan), ["psx/Sea/Orbit.chd", "snes/Orbit.sfc"]);
        assert_eq!(notes(&scan), [("link-loop", "psx/Sea/again")]);
    }

    #[test]
    fn folders_that_link_to_each_other_end() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a/Orbit.nes", b"x");
        write(dir.path(), "b/Orbit.sfc", b"x");
        symlink(dir.path().join("b"), dir.path().join("a/to-b")).unwrap();
        symlink(dir.path().join("a"), dir.path().join("b/to-a")).unwrap();
        let scan = scan(dir.path(), &()).unwrap();
        assert_eq!(
            paths(&scan),
            ["a/Orbit.nes", "a/to-b/Orbit.sfc", "b/Orbit.sfc", "b/to-a/Orbit.nes"]
        );
        assert_eq!(notes(&scan), [("link-loop", "a/to-b/to-a"), ("link-loop", "b/to-a/to-b")]);
    }

    #[test]
    fn a_link_inside_is_followed_and_one_leading_outside_is_not() {
        let outside = tempfile::tempdir().unwrap();
        write(outside.path(), "private.nes", b"x");
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "megadrive/Orbit.md", b"x");
        symlink("megadrive", dir.path().join("genesis")).unwrap();
        symlink(outside.path(), dir.path().join("nes")).unwrap();
        symlink("gone.nes", dir.path().join("broken.nes")).unwrap();
        let scan = scan(dir.path(), &()).unwrap();
        assert_eq!(paths(&scan), ["genesis/Orbit.md", "megadrive/Orbit.md"]);
        assert_eq!(scan.files[0].link_to.as_deref(), Some("megadrive/Orbit.md"));
        assert_eq!(scan.files[1].link_to, None);
        assert_eq!(notes(&scan), [("link-outside", "nes"), ("unreadable", "broken.nes")]);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "Orbit.nes", b"x");
        let locked = dir.path().join("Orbit.nes");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        // The administrator can read everything.
        if File::open(&locked).is_ok() {
            return;
        }
        let scan = scan(dir.path(), &()).unwrap();
        assert!(scan.files.is_empty());
        assert_eq!(notes(&scan), [("unreadable", "Orbit.nes")]);
    }

    #[test]
    fn stopping_a_scan_of_50_000_files_returns_what_was_found() {
        let dir = tempfile::tempdir().unwrap();
        // 500 real files, seen through 100 folders.
        for n in 0..500 {
            write(dir.path(), &format!("000/{n}.nes"), b"");
        }
        for n in 1..100 {
            symlink("000", dir.path().join(format!("{n:03}"))).unwrap();
        }
        let stopped = scan(dir.path(), &StopAfter(20_000, AtomicUsize::new(0))).unwrap();
        assert!(!stopped.complete);
        assert!((19_000..20_000).contains(&stopped.files.len()), "{}", stopped.files.len());
        assert!(stopped.files.is_sorted_by(|a, b| a.path < b.path));

        let whole = scan(dir.path(), &()).unwrap();
        assert!(whole.complete);
        assert_eq!(whole.files.len(), 50_000);
        assert_eq!(whole.below("042").len(), 500);
    }
}
