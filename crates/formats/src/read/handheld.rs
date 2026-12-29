//! Not written yet.

use super::ReadError;
use crate::detect::Found;
use crate::model::SourceLibrary;

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    Err(ReadError::NotYet { name: found.name.clone() })
}
