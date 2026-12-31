use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, Error>;

/// Every failure the window has to tell apart. Add a variant only when the screen
/// or a caller treats it differently.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("the catalog could not be read or written: {0}")]
    Catalog(rusqlite::Error),
    #[error("stopped")]
    Cancelled,
    #[error("the drive with the vault is not connected: {0}")]
    DriveOffline(PathBuf),
    #[error("the destination is not connected: {0}")]
    DestinationOffline(PathBuf),
    #[error("there is no vault at {0}")]
    VaultMissing(PathBuf),
    #[error("the catalog is damaged: {0}")]
    CatalogDamaged(String),
    #[error("the vault was made by a newer version of the app (schema {0})")]
    NewerVault(i64),
    #[error("the vault is already open")]
    AlreadyOpen,
    #[error("{0}")]
    Refused(String),
    /// The card at a remembered destination's place carries this vault's mark, but not that of
    /// the destination's last export. A mark is random, so nothing tells an older card from a
    /// newer one or a copy. The person can say that it is the card
    /// ([`crate::export::destinations::move_here`] with `folder`).
    #[error("{message}")]
    OtherCard { destination: i64, folder: PathBuf, message: String },
    #[error("{0}")]
    Invalid(String),
    /// A request online would have sent a path or a name that the person didn't agree to send.
    /// Only the game it was for is left out.
    #[error("{0}")]
    Private(String),
    /// A site's answer about one game can't be used, such as one that can't be read or is too
    /// large. Only that game is left out.
    #[error("{0}")]
    Unusable(String),
    /// A site online asked not to be asked again before `until`, in seconds since 1970.
    #[error("{site} asked to wait until {}", formats::model::utc(.until * 1000))]
    Wait { site: String, until: u64 },
}

impl From<rusqlite::Error> for Error {
    /// Damage can show up in any query, and the way out is always a backup.
    fn from(error: rusqlite::Error) -> Error {
        use rusqlite::ErrorCode::{DatabaseCorrupt, DiskFull, NotADatabase};
        match error.sqlite_error_code() {
            Some(DatabaseCorrupt | NotADatabase) => Error::CatalogDamaged(error.to_string()),
            Some(DiskFull) => Error::Io {
                path: crate::catalog::FILE_NAME.into(),
                source: std::io::ErrorKind::StorageFull.into(),
            },
            _ => Error::Catalog(error),
        }
    }
}

/// Adds the path to an I/O error.
pub trait IoPath<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T>;
}

impl<T> IoPath<T> for std::io::Result<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T> {
        self.map_err(|source| Error::Io { path: path.into(), source })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalog_on_a_full_drive_says_that_the_drive_is_full() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        let limit = "PRAGMA max_page_count = 2; CREATE TABLE notes (text TEXT);";
        db.execute_batch(limit).unwrap();
        let full = db.execute("INSERT INTO notes VALUES (hex(zeroblob(99999)))", ()).unwrap_err();
        let Error::Io { source, .. } = Error::from(full) else { panic!("another kind") };
        assert_eq!(source.kind(), std::io::ErrorKind::StorageFull);
    }
}
