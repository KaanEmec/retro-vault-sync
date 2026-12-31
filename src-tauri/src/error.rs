use engine::Error;
use serde::Serialize;
use std::io::ErrorKind;
use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, ApiError>;

/// What a rejected command answers. `kind` is one of the names in `types.ts`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ApiError {
    pub kind: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<FolderQuestion>,
}

/// With `source_folder_missing`: a folder that the source's settings name and that isn't here.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FolderQuestion {
    pub holds: &'static str,
    pub configured: String,
    pub suggestion: Option<PathBuf>,
}

impl ApiError {
    pub fn new(kind: &'static str, message: impl Into<String>) -> ApiError {
        ApiError { kind, message: message.into(), folder: None }
    }
}

pub fn refused(message: impl Into<String>) -> ApiError {
    ApiError::new("refused", message)
}

impl From<Error> for ApiError {
    fn from(error: Error) -> ApiError {
        let kind = match &error {
            Error::Io { source, .. } if source.kind() == ErrorKind::StorageFull => "disk_full",
            Error::Io { .. } => "io",
            Error::Catalog(_) => "catalog",
            Error::Cancelled => "cancelled",
            Error::DriveOffline(_) => "drive_offline",
            Error::DestinationOffline(_) => "destination_offline",
            Error::VaultMissing(_) => "vault_missing",
            Error::CatalogDamaged(_) => "catalog_damaged",
            Error::NewerVault(_) => "newer_vault",
            Error::AlreadyOpen => "already_open",
            Error::Refused(_) => "refused",
            Error::Invalid(_) => "invalid",
            Error::Wait { .. } => "wait",
            Error::Private(_) => "private",
            Error::Unusable(_) => "unusable",
        };
        ApiError::new(kind, error.to_string())
    }
}
