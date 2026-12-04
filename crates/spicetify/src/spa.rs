use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::error::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaFingerprint {
    pub modified_nanos: u128,
    pub len: u64,
}

pub fn fingerprint(path: &Path) -> Result<Option<SpaFingerprint>> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let modified = metadata.modified()?.duration_since(UNIX_EPOCH)?.as_nanos();
    Ok(Some(SpaFingerprint { modified_nanos: modified, len: metadata.len() }))
}
