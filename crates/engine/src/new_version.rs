//! Whether a newer version of the app is out. The app asks GitHub only when the person presses
//! the button, and it never downloads or installs anything itself.

use std::io::Read;

use serde::Deserialize;

use crate::reference::database_download::{agent, failed};
use crate::{Error, Result};

#[cfg(test)]
mod tests;

/// The public repository on GitHub, as `owner/name` (D-70). While this is empty the app can't
/// look for new versions.
pub const REPOSITORY: &str = "KaanEmec/retro-vault-sync";

/// The page of the newest release, with its installers and what changed.
pub fn release_page() -> Result<String> {
    Ok(format!("https://github.com/{}/releases/latest", repository()?))
}

/// The newest published version, or `None` while none is published. Drafts and prereleases
/// don't count.
pub fn latest() -> Result<Option<String>> {
    latest_at(&format!("https://api.github.com/repos/{}/releases/latest", repository()?))
}

fn repository() -> Result<&'static str> {
    if REPOSITORY.is_empty() {
        return Err(Error::Refused(
            "This copy of the app doesn't know where new versions are published.".into(),
        ));
    }
    Ok(REPOSITORY)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

fn latest_at(url: &str) -> Result<Option<String>> {
    let response = agent(url)?
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .config()
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|e| failed(url, e))?;
    match response.status().as_u16() {
        200 => {}
        404 => return Ok(None),
        status => return Err(failed(url, format!("the server answered {status}"))),
    }
    let mut body = String::new();
    let reader = response.into_body().into_reader();
    reader.take(1 << 20).read_to_string(&mut body).map_err(|e| failed(url, e))?;
    let release: Release = serde_json::from_str(&body).map_err(|e| failed(url, e))?;
    Ok(Some(release.tag_name.trim_start_matches('v').to_owned()))
}

/// Whether `latest` comes after `current`, as in 1.10.0 after 1.9.2, and 1.0.0 after
/// 1.0.0-rc.1. A version that isn't plain numbers is newer when it differs.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (numbers(latest), numbers(current)) {
        (Some((latest, release)), Some((current, current_release))) => {
            latest > current || (latest == current && release && !current_release)
        }
        _ => latest.trim_start_matches('v') != current.trim_start_matches('v'),
    }
}

/// The numbers without trailing zeros, and whether it is a release rather than a prerelease.
fn numbers(version: &str) -> Option<(Vec<u64>, bool)> {
    let version = version.trim_start_matches('v').split('+').next()?;
    let (version, release) = match version.split_once('-') {
        Some((version, _)) => (version, false),
        None => (version, true),
    };
    let mut numbers: Vec<u64> =
        version.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    while numbers.last() == Some(&0) {
        numbers.pop();
    }
    Some((numbers, release))
}
