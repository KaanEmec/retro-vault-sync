use super::*;
use crate::scan::scan;
use fixtures::rom::{self, N64Order};
use fixtures::{bytes, disc, write, zip};

fn hash_files(files: &[(&str, Vec<u8>)]) -> Vec<Vec<FileHash>> {
    let dir = tempfile::tempdir().unwrap();
    files.iter().for_each(|(path, data)| write(dir.path(), path, data));
    let scan = scan(dir.path(), &()).unwrap();
    let hash =
        |(path, _): &(&str, _)| full(&scan.full_path(path), scan.find(path).unwrap(), &()).unwrap();
    files.iter().map(hash).collect()
}

fn hash_one(path: &str, data: Vec<u8>) -> Vec<FileHash> {
    hash_files(&[(path, data)]).remove(0)
}

fn value<'a>(hashes: &'a [FileHash], scope: &str, algo: &str) -> &'a str {
    let hash = hashes.iter().find(|hash| hash.scope == scope && hash.algo == algo);
    hash.and_then(|hash| hash.value.as_deref()).unwrap_or_else(|| panic!("no {algo} for {scope}"))
}

/// Digests of `data` as they should appear for `scope`.
fn expect(scope: &str, data: &[u8]) -> Vec<FileHash> {
    let hash = |algo, value| done(scope.into(), algo, value, Some(data.len() as u64));
    vec![
        hash("crc32", format!("{:08x}", crc32fast::hash(data))),
        hash("md5", hex(&Md5::digest(data))),
        hash("sha1", hex(&Sha1::digest(data))),
        hash("sha256", hex(&Sha256::digest(data))),
    ]
}

#[test]
fn a_known_text_has_its_published_digests() {
    let hashes = hash_one("abc.bin", b"abc".to_vec());
    assert_eq!(value(&hashes, RAW, "crc32"), "352441c2");
    assert_eq!(value(&hashes, RAW, "md5"), "900150983cd24fb0d6963f7d28e17f72");
    assert_eq!(value(&hashes, RAW, "sha1"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    let sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(value(&hashes, RAW, "sha256"), sha256);
}

#[test]
fn a_nes_game_with_and_without_header_has_the_same_content() {
    let with = rom::nes(1);
    let without = with[16..].to_vec();
    let hashes = hash_one("Orbit.nes", with);
    assert_eq!(hashes[4..], expect(HEADERLESS, &without));
    assert_eq!(hash_one("Orbit.bin", without.clone()), expect(RAW, &without));
}

#[test]
fn every_known_header_is_left_out() {
    let content = bytes(1, 0x8000);
    let headers: &[(&str, &[u8], usize)] = &[
        ("a.fds", b"FDS\x1A", 16),
        ("a.a78", b"\x01ATARI7800", 128),
        ("a.lnx", b"LYNX\0", 64),
        ("a.0", b"EmuSCV", 32),
        ("a.neo", b"NEO\x01", 4096),
        ("a.smc", b"", 512),
        ("a.pce", b"", 512),
    ];
    for (name, magic, size) in headers {
        let mut data = magic.to_vec();
        data.resize(*size, 0);
        data.extend(&content);
        assert_eq!(hash_one(name, data)[4..], expect(HEADERLESS, &content), "{name}");
    }
}

#[test]
fn nothing_is_cut_from_a_file_that_only_has_the_size_of_a_copier_dump() {
    let hashes = hash_one("Orbit.bin", bytes(1, 0x8000 + 512));
    assert!(hashes.iter().all(|hash| hash.scope == RAW));
}

#[test]
fn the_three_n64_byte_orders_have_one_digest() {
    let big = rom::n64(1, N64Order::Big);
    // File types are often wrong, so all three carry the same.
    let swapped = hash_one("Orbit.z64", rom::n64(1, N64Order::Swapped));
    let little = hash_one("Orbit.z64", rom::n64(1, N64Order::Little));
    assert_eq!(hash_one("Orbit.z64", big.clone()), expect(RAW, &big));
    assert_eq!(swapped[4..], expect(HEADERLESS, &big));
    assert_eq!(little[4..], expect(HEADERLESS, &big));
}

#[test]
fn an_interleaved_mega_drive_dump_has_the_digest_of_the_plain_one() {
    // Larger than one read, so that blocks cross its border.
    let mut plain = rom::mega_drive(1);
    plain.extend(bytes(2, CHUNK + BLOCK - plain.len()));
    let mut smd = vec![0; 512];
    for block in plain.chunks(BLOCK) {
        smd.extend(block.iter().skip(1).step_by(2));
        smd.extend(block.iter().step_by(2));
    }
    assert_eq!(hash_one("Orbit.smd", smd)[4..], expect(HEADERLESS, &plain));
}

#[test]
fn a_zip_and_its_extracted_file_share_the_content_digests() {
    let game = rom::nes(1);
    let hashes = hash_files(&[("a.nes", game.clone()), ("a.zip", zip(&[("Orbit.nes", &game)]))]);
    for algo in ["crc32", "md5", "sha1", "sha256"] {
        let (plain, packed) = (&hashes[0], &hashes[1]);
        assert_eq!(value(plain, RAW, algo), value(packed, "member:Orbit.nes", algo));
        assert_eq!(
            value(plain, HEADERLESS, algo),
            value(packed, "member-headerless:Orbit.nes", algo)
        );
        assert_ne!(value(plain, RAW, algo), value(packed, RAW, algo));
    }
}

#[test]
fn a_renamed_file_keeps_its_digests() {
    let hashes =
        hash_files(&[("Orbit.sfc", rom::snes(1, true)), ("sub/xk-0042.sfc", rom::snes(1, true))]);
    assert_eq!(hashes[0], hashes[1]);
}

#[test]
fn listed_hashes_come_from_the_archive_table_and_the_chd_header() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.zip", &zip(&[("Orbit.nes", b"abc")]));
    write(dir.path(), "b.chd", &disc::chd(7, b"CHT2", None));
    write(dir.path(), "c.nes", b"abc");
    let scan = scan(dir.path(), &()).unwrap();
    let hashes = |path| listed(&scan.full_path(path), scan.find(path).unwrap());
    assert_eq!(value(&hashes("a.zip"), "member:Orbit.nes", "crc32"), "352441c2");
    assert_eq!(value(&hashes("b.chd"), CHD, "sha1"), hex(&bytes(7, 20)));
    assert_eq!(value(&hashes("b.chd"), CHD_DATA, "sha1"), hex(&bytes(!7, 20)));
    assert!(hashes("c.nes").is_empty());
}

struct Stop;

impl Progress for Stop {
    fn cancelled(&self) -> bool {
        true
    }
}

#[test]
fn hashing_can_be_stopped() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.nes", b"abc");
    let scan = scan(dir.path(), &()).unwrap();
    let result = full(&scan.full_path("a.nes"), &scan.files[0], &Stop);
    assert!(matches!(result, Err(Error::Cancelled)));
}
