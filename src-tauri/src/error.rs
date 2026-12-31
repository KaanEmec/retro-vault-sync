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
    /// With `other_card`: the person can say that the card is the destination's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<Box<CardQuestion>>,
}

/// A card at a remembered destination's place with another mark than its last export's. The
/// answer "This is the card" is `move_destination_here` with these.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardQuestion {
    pub destination_id: i64,
    pub path: PathBuf,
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
        ApiError { kind, message: message.into(), folder: None, card: None }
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
            Error::OtherCard { .. } => "other_card",
            Error::Invalid(_) => "invalid",
            Error::Wait { .. } => "wait",
            Error::Private(_) => "private",
            Error::Unusable(_) => "unusable",
        };
        let card = match &error {
            Error::OtherCard { destination, folder, .. } => {
                Some(Box::new(CardQuestion { destination_id: *destination, path: folder.clone() }))
            }
            _ => None,
        };
        ApiError { card, ..ApiError::new(kind, error.to_string()) }
    }
}
