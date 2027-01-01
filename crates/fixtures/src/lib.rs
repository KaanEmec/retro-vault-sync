//! Invented libraries for tests. Nothing here comes from a real game, BIOS or cover.
//!
//! Everything is deterministic: the same call gives the same bytes on every system.
//! These are test helpers, so they panic when the file system fails.

pub mod disc;
mod layouts;
mod media;
pub mod rom;
pub mod screenscraper;
mod skyscraper;
mod snapshot;

pub use layouts::{alternate_cover, cover, layout_a, layout_b};
pub use media::{jpeg, png, zip};
pub use skyscraper::{CachedGame, FEBRUARY, JANUARY, skyscraper_cache};
pub use snapshot::{Diff, Snapshot};

/// An invented listing of a folder of the libretro thumbnails, as their web server lists one:
/// links to the pictures, with their names encoded. No name is of a real game.
pub const THUMBNAIL_LIST: &str = include_str!("thumbnail-list.html");

use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// Writes one file below `root`, creating its folders. `path` uses `/`.
/// A path ending in `/` creates an empty folder.
pub fn write(root: &Path, path: &str, bytes: &[u8]) {
    let target = root.join(path);
    if path.ends_with('/') {
        fs::create_dir_all(&target).expect("create fixture folder");
        return;
    }
    let folder = target.parent().expect("a file has a folder");
    fs::create_dir_all(folder).expect("create fixture folder");
    fs::write(&target, bytes).expect("write fixture file");
}

/// Writes many files: `tree(root, &[("Roms/GBA/Orbit.gba", &rom::gba(1))])`.
pub fn tree(root: &Path, files: &[(&str, &[u8])]) {
    for (path, bytes) in files {
        write(root, path, bytes);
    }
}

/// A bin for the vault that `path` is in: the folder `bin` beside it. So tests leave nothing in
/// the computer's own.
pub fn bin(path: &Path) -> std::io::Result<()> {
    let vault = path.ancestors().find(|folder| folder.join("library.sqlite").is_file());
    let bin = vault.expect("the file is in a vault").with_file_name("bin");
    fs::create_dir_all(&bin)?;
    fs::rename(path, bin.join(path.file_name().expect("a file has a name")))
}

/// Puts a link to the folder `to` at `at`. A relative `to` is seen from the folder of the link. On
/// Windows it is a junction, because only some people may make a symbolic link there.
pub fn link(to: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).expect("link a folder");
    #[cfg(windows)]
    {
        // `mklink` takes what follows a `/` for a switch.
        let plain = |path: &Path| path.components().collect::<std::path::PathBuf>();
        let to = plain(&at.with_file_name("").join(to));
        let mut link = std::process::Command::new("cmd");
        let made = link.args(["/C", "mklink", "/J"]).args([plain(at), to]).output();
        assert!(made.expect("run mklink").status.success(), "link {}", at.display());
    }
}

/// Makes `path` a folder that can be renamed while files in it are open, because a drive goes away
/// whatever is open on it. Windows refuses that for an ordinary folder, but not for a link to one.
pub fn drive(path: &Path) {
    let name = path.file_name().expect("a folder has a name").to_string_lossy();
    let real = path.with_file_name(format!(".drive {name}"));
    let folder = if cfg!(windows) { &*real } else { path };
    fs::create_dir_all(folder).expect("create fixture folder");
    if cfg!(windows) {
        link(&real, path);
    }
}

/// Starts a program that the system lists by this name, until the test kills it or 30 seconds
/// pass.
pub fn program(folder: &Path, name: &str) -> Child {
    let name = if cfg!(windows) && !name.ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let program = folder.join(name);
    // The `sleep` of Ubuntu 26.04 refuses to run by another name, but a shell does. It waits for
    // a line that never comes.
    #[cfg(target_os = "linux")]
    let (made, wait) = (std::os::unix::fs::symlink("/bin/sh", &program), ["-c", "read line"]);
    // macOS lists the file's own name, so a link isn't enough.
    #[cfg(target_os = "macos")]
    let (made, wait) = (fs::copy("/bin/sleep", &program), ["30"]);
    // Windows has no `sleep`, but `ping` waits a second between two calls.
    #[cfg(windows)]
    let (made, wait) =
        (fs::copy(r"C:\Windows\System32\PING.EXE", &program), ["-n", "30", "127.0.0.1"]);
    made.expect("make the program");
    let mut command = Command::new(&program);
    command.args(wait).stdin(Stdio::piped()).stdout(Stdio::null());
    command.spawn().expect("start the program")
}

/// Whether Windows lets nobody read this file while its vault is open. SQLite's index of its log
/// holds only page numbers, and the other file is empty.
pub fn is_locked(path: &Path) -> bool {
    let locked = ["library.sqlite-shm", ".vault.lock"];
    cfg!(windows) && path.file_name().is_some_and(|name| locked.iter().any(|one| name == *one))
}

/// `len` bytes of noise that depend only on `seed` (SplitMix64).
pub fn bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed;
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        out.extend_from_slice(&(z ^ (z >> 31)).to_le_bytes());
    }
    out.truncate(len);
    out
}

/// Copies `value` into `target` at `offset`.
fn put(target: &mut [u8], offset: usize, value: &[u8]) {
    target[offset..offset + value.len()].copy_from_slice(value);
}
