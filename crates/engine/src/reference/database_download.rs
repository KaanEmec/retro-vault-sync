//! Getting the game database: a plain GET that resumes, or a file the person
//! picks. The request says nothing about the person's games.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use flate2::read::GzDecoder;
use serde::Deserialize;
use ureq::tls::{Certificate, RootCerts, TlsConfig};

use super::Reference;
use crate::error::IoPath;
use crate::progress::Progress;
use crate::{Error, Result, hash};

#[cfg(test)]
mod tests;

/// NOT DECIDED YET: where the database is published. While this is empty the
/// app offers no download.
pub const MANIFEST_URL: &str = "";

/// Far above the real database, low enough to stop a gzip bomb.
const MAX_DATABASE_BYTES: u64 = 4 << 30;

/// What is published next to the database.
#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub version: String,
    /// The database, gzip compressed or plain.
    pub url: String,
    /// Of the file at `url`.
    pub sha256: String,
    pub size: u64,
}

/// What can be downloaded, or `None` when the feature is off.
pub fn offer() -> Result<Option<Manifest>> {
    manifest_at(MANIFEST_URL)
}

fn manifest_at(url: &str) -> Result<Option<Manifest>> {
    if url.is_empty() {
        return Ok(None);
    }
    let mut body = String::new();
    let response = get(url, 0)?;
    let reader = response.into_body().into_reader();
    reader.take(64 << 10).read_to_string(&mut body).map_err(|e| failed(url, e))?;
    serde_json::from_str(&body).map(Some).map_err(|e| failed(url, e))
}

pub(crate) fn failed(url: &str, why: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("could not download {url}: {why}"))
}

fn get(url: &str, from: u64) -> Result<ureq::http::Response<ureq::Body>> {
    let mut request = agent(url)?.get(url);
    if from > 0 {
        request = request.header("Range", &format!("bytes={from}-"));
    }
    request.call().map_err(|e| failed(url, e))
}

/// A client for `url`, which must be HTTPS or on this computer.
pub(crate) fn agent(url: &str) -> Result<ureq::Agent> {
    let secure = is_secure(url)?;
    // Ring, and the certificates this computer trusts. rustls marks ring as old for
    // lacking post-quantum key exchange; its successor brings more licences.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let store = rustls_native_certs::load_native_certs().certs;
    let trusted: Vec<_> = store.iter().map(|c| Certificate::from_der(c).to_owned()).collect();
    let tls = TlsConfig::builder()
        .unversioned_rustls_crypto_provider(provider)
        .root_certs(RootCerts::from(trusted))
        .build();
    Ok(ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(secure)
        .user_agent(format!("RetroVaultSync/{}", crate::VERSION))
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .into())
}

/// Whether `url` is HTTPS. Plain HTTP only reaches this computer, and other addresses are refused.
pub(crate) fn is_secure(url: &str) -> Result<bool> {
    let secure = url.starts_with("https://");
    if !secure && !url.starts_with("http://127.0.0.1:") {
        return Err(failed(url, "not an HTTPS address"));
    }
    Ok(secure)
}

/// The unfinished download. Its name carries the digest, so an older version's
/// remains are never continued.
fn part_of(database: &Path, sha256: &str) -> PathBuf {
    let mut name = database.as_os_str().to_owned();
    name.push(format!(".{}.part", &sha256[..16]));
    PathBuf::from(name)
}

fn remove_parts(database: &Path, keep: Option<&Path>) -> Result<()> {
    let (Some(folder), Some(name)) = (database.parent(), database.file_name()) else {
        return Ok(());
    };
    let prefix = format!("{}.", name.to_string_lossy());
    let Ok(entries) = fs::read_dir(folder) else { return Ok(()) };
    for entry in entries {
        let path = entry.at(folder)?.path();
        let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if file.starts_with(&prefix) && file.ends_with(".part") && keep != Some(&path) {
            fs::remove_file(&path).at(&path)?;
        }
    }
    Ok(())
}

/// Downloads and installs. A stopped download is continued by the next call.
/// The old database stays until the new one is complete and checked. Close every
/// [`Reference`] to it first: Windows does not replace an open file.
pub fn download(manifest: &Manifest, database: &Path, progress: &dyn Progress) -> Result<()> {
    let sha256 = manifest.sha256.to_ascii_lowercase();
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(failed(&manifest.url, "the manifest has no usable checksum"));
    }
    if let Some(folder) = database.parent() {
        fs::create_dir_all(folder).at(folder)?;
    }
    let part = part_of(database, &sha256);
    remove_parts(database, Some(&part))?;
    fetch(manifest, &part, progress)?;
    if hash::sha256(&part, progress)? != sha256 {
        fs::remove_file(&part).at(&part)?;
        return Err(failed(&manifest.url, "the file is damaged and was thrown away, try again"));
    }
    let installed = install(&part, database);
    fs::remove_file(&part).at(&part)?;
    installed
}

/// Fills `part` up to the size of the manifest, asking only for what is missing.
fn fetch(manifest: &Manifest, part: &Path, progress: &dyn Progress) -> Result<()> {
    let url = &manifest.url;
    let mut have = fs::metadata(part).map_or(0, |m| m.len());
    if have == manifest.size {
        return Ok(());
    }
    if have > manifest.size {
        have = 0;
    }
    let response = get(url, have)?;
    let resumed = response.status() == 206
        && response
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with(&format!("bytes {have}-")));
    if !resumed {
        if response.status() != 200 {
            return Err(failed(url, format!("the server answered {}", response.status())));
        }
        have = 0;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(!resumed)
        .append(resumed)
        .open(part)
        .at(part)?;
    let mut body = response.into_body().into_reader();
    let mut buffer = vec![0; 64 << 10];
    loop {
        progress.check()?;
        let read = body.read(&mut buffer).map_err(|e| failed(url, e))?;
        if read == 0 {
            break;
        }
        have += read as u64;
        if have > manifest.size {
            drop(file);
            fs::remove_file(part).at(part)?;
            return Err(failed(url, "the file is larger than announced"));
        }
        file.write_all(&buffer[..read]).at(part)?;
        progress.report("download", have, manifest.size, "");
    }
    if have < manifest.size {
        return Err(failed(url, "the download stopped halfway, try again to continue"));
    }
    file.sync_all().at(part)
}

/// Puts a database file, gzip compressed or plain, in place. This is also how a
/// person without a connection adds one they copied.
pub fn install(file: &Path, database: &Path) -> Result<()> {
    let folder = database.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(folder).at(folder)?;
    let mut source = File::open(file).at(file)?;
    let mut magic = [0; 2];
    let gzip = source.read_exact(&mut magic).is_ok() && magic == [0x1f, 0x8b];
    let source = File::open(file).at(file)?;
    let reader: Box<dyn Read> =
        if gzip { Box::new(GzDecoder::new(source)) } else { Box::new(source) };
    let mut temp = tempfile::NamedTempFile::new_in(folder).at(folder)?;
    let copied = io::copy(&mut reader.take(MAX_DATABASE_BYTES + 1), &mut temp).at(file)?;
    if copied > MAX_DATABASE_BYTES {
        return Err(Error::Invalid(format!("{}: too large for a game database", file.display())));
    }
    temp.as_file().sync_all().at(database)?;
    // Closed before the rename.
    let temp = temp.into_temp_path();
    Reference::open(&temp).map_err(|_| {
        Error::Invalid(format!("{}: not a game database this app can read", file.display()))
    })?;
    temp.persist(database).map_err(|e| e.error).at(database)
}

/// Removes the database and any unfinished download. Matches stay in the vault.
pub fn remove(database: &Path) -> Result<()> {
    remove_parts(database, None)?;
    match fs::remove_file(database) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e).at(database),
        _ => Ok(()),
    }
}
