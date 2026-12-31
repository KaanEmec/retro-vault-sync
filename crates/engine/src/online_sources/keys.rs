//! The computer's own key store: the Keychain on macOS, the Credential Manager on Windows and
//! the Secret Service of the desktop on Linux. A key is read when a request needs it and never
//! goes into the vault, a file, a log or a message.

use crate::{Error, Result};

/// Where keys are kept. Tests keep them in memory, because a server has no key store.
pub trait Keys: Send + Sync {
    fn get(&self, site: &str, name: &str) -> Result<Option<String>>;
    fn set(&self, site: &str, name: &str, value: &str) -> Result<()>;
    fn delete(&self, site: &str, name: &str) -> Result<()>;
}

/// The key store of the computer.
pub struct SystemKeys;

/// How the key store lists the app's keys, as `<site> <name>` below it.
const SERVICE: &str = "Retro Vault Sync";

fn entry(site: &str, name: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, &format!("{site} {name}")).map_err(failed)
}

/// The store's own words: they never hold the key.
fn failed(error: keyring::Error) -> Error {
    Error::Refused(format!("The computer's key store didn't answer: {error}"))
}

impl Keys for SystemKeys {
    fn get(&self, site: &str, name: &str) -> Result<Option<String>> {
        match entry(site, name)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(failed(error)),
        }
    }

    fn set(&self, site: &str, name: &str, value: &str) -> Result<()> {
        entry(site, name)?.set_password(value).map_err(failed)
    }

    fn delete(&self, site: &str, name: &str) -> Result<()> {
        match entry(site, name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(failed(error)),
        }
    }
}
