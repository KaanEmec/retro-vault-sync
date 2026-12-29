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
    #[error("{0}")]
    Invalid(String),
}

impl From<rusqlite::Error> for Error {
    /// Damage can show up in any query, and the way out is always a backup.
    fn from(error: rusqlite::Error) -> Error {
        use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
        match error.sqlite_error_code() {
            Some(DatabaseCorrupt | NotADatabase) => Error::CatalogDamaged(error.to_string()),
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
