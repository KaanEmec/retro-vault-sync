//! A short log file for bug reports: what failed, and when. It never holds the content of a
//! file, only messages of the app, without logins and without the name of the person's home folder.

use crate::computer::reveal;
use crate::error::{ApiError, Result};
use crate::state::App;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const MAX_BYTES: u64 = 1 << 20;

fn path(app: &App) -> PathBuf {
    app.folders.logs.join("retro-vault-sync.log")
}

pub fn failure(app: &App, what: &str, error: &ApiError) {
    // Later lines of a message can quote the file that it is about.
    let message = error.message.lines().next().unwrap_or_default();
    let mut message = without_logins(message);
    if let Some(home) = std::env::home_dir() {
        message = without_home(&message, &home);
    }
    write(app, &format!("{what} failed: {}: {message}", error.kind));
}

/// A log that can't be written is no reason to stop anything.
pub fn write(app: &App, line: &str) {
    let path = path(app);
    let is_full = fs::metadata(&path).is_ok_and(|about| about.len() > MAX_BYTES);
    if is_full {
        let _ = fs::rename(&path, path.with_extension("old.log"));
    }
    let _ = fs::create_dir_all(&app.folders.logs);
    if let Ok(mut file) = File::options().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{} {line}", time_text(OffsetDateTime::now_utc()));
    }
}

/// Takes out the home folder, and the name of the person where a drive's path holds it.
fn without_home(text: &str, home: &Path) -> String {
    let home = home.to_string_lossy();
    let name = home.rsplit(['/', '\\']).next().unwrap_or_default();
    if name.is_empty() {
        return text.into();
    }
    let text = text.replace(&*home, "~");
    let text = text.replace(&format!("/{name}/"), "/(user)/");
    text.replace(&format!("\\{name}\\"), "\\(user)\\")
}

/// Takes out what stands before the `@` of a server, also a word with spaces in it.
fn without_users(text: &str) -> String {
    let mut parts = text.split("//");
    let mut kept = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let server = part.split('/').next().unwrap_or_default();
        let user = server.rfind('@').map_or(0, |at| at + 1);
        kept = kept + "//" + &part[user..];
    }
    kept
}

/// Takes out logins that a message can hold: `smb://name:word@nas/games` and `password = word`.
fn without_logins(text: &str) -> String {
    const SECRETS: [&str; 6] = ["password", "passwd", "pass", "token", "secret", "key"];
    let text = without_users(text).replace(" =", "=");
    let mut hide_next = false;
    let words = text.split(' ').map(|word| {
        if std::mem::take(&mut hide_next) {
            return "(hidden)".to_string();
        }
        if let Some((scheme, rest)) = word.split_once("//")
            && let Some((_, host)) = rest.rsplit_once('@')
        {
            return format!("{scheme}//{host}");
        }
        let Some(at) = word.find(['=', ':']) else { return word.to_string() };
        let name = word[..at].to_lowercase();
        if !SECRETS.iter().any(|secret| name.trim_matches(['"', '\'']).ends_with(secret)) {
            return word.to_string();
        }
        hide_next = at + 1 == word.len();
        format!("{}(hidden)", &word[..=at])
    });
    words.collect::<Vec<_>>().join(" ")
}

pub fn show_logs(app: &App) -> Result<()> {
    let path = path(app);
    if !path.exists() {
        write(app, &format!("version {}, nothing failed yet", engine::VERSION));
    }
    reveal(&path)
}

/// UTC such as `2026-12-30T01:02:03Z`.
pub fn time_text(time: OffsetDateTime) -> String {
    let time = time.replace_nanosecond(0).unwrap_or(time);
    time.format(&Rfc3339).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_the_person_never_reaches_the_log() {
        for (home, message, kept) in [
            ("/Users/ada", "/Users/ada/Games: gone", "~/Games: gone"),
            ("/home/ada", "/run/media/ada/SD/Roms: full", "/run/media/(user)/SD/Roms: full"),
            (r"C:\Users\ada", r"C:\Users\ada\Games: gone", r"~\Games: gone"),
            (r"C:\Users\ada", r#""C:\\Users\\ada\\Games""#, r#""C:\\Users\\(user)\\Games""#),
            ("/", "/Games: gone", "/Games: gone"),
        ] {
            assert_eq!(without_home(message, Path::new(home)), kept);
        }
    }

    #[test]
    fn a_login_never_reaches_the_log() {
        for (message, kept) in [
            ("smb://mia:hush@nas/games: gone", "smb://nas/games: gone"),
            ("line 3: password=hush here", "line 3: password=(hidden) here"),
            ("//mia:hush@nas/games: gone", "//nas/games: gone"),
            ("//mia:hush word@nas/games: gone", "//nas/games: gone"),
            ("mount \"//mia:hush@nas/games\"", "mount \"//nas/games\""),
            ("pass=hush here", "pass=(hidden) here"),
            ("password = hush here", "password=(hidden) (hidden) here"),
            ("token =hush", "token=(hidden)"),
            ("\"api_key\": \"hush\"", "\"api_key\":(hidden) (hidden)"),
            ("/Games/Token Quest.sfc: not found", "/Games/Token Quest.sfc: not found"),
        ] {
            assert_eq!(without_logins(message), kept);
        }
    }
}
