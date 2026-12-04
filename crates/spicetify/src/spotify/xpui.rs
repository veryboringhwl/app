use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::error::Result;

const PACKED_FILE: &str = "xpui.spa";
const UNPACKED_DIR: &str = "xpui";
const PACKED_BACKUP_FILE: &str = "xpui.spa.backup";
const UNPACKED_BACKUP_DIR: &str = "xpui.backup";
const STAGING_DIR: &str = "xpui.tmp";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaFingerprint {
    pub modified_nanos: u128,
    pub len: u64,
}

#[must_use]
pub fn packed(apps: &Path) -> PathBuf {
    apps.join(PACKED_FILE)
}

#[must_use]
pub fn unpacked(apps: &Path) -> PathBuf {
    apps.join(UNPACKED_DIR)
}

#[must_use]
pub fn packed_backup(apps: &Path) -> PathBuf {
    apps.join(PACKED_BACKUP_FILE)
}

#[must_use]
pub fn unpacked_backup(apps: &Path) -> PathBuf {
    apps.join(UNPACKED_BACKUP_DIR)
}

#[must_use]
pub fn staging(apps: &Path) -> PathBuf {
    apps.join(STAGING_DIR)
}

#[must_use]
pub fn is_packed(path: &Path) -> bool {
    path.file_name().and_then(|name| name.to_str()) == Some(PACKED_FILE)
}

#[must_use]
pub fn is_packed_backup(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".spa.backup"))
}

#[must_use]
pub fn restore_target(backup: &Path) -> PathBuf {
    let name = backup.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    name.strip_suffix(".backup")
        .map_or_else(|| backup.to_path_buf(), |stripped| backup.with_file_name(stripped))
}

#[must_use]
pub fn unpacked_for(spa: &Path) -> PathBuf {
    let name = spa.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    name.strip_suffix(".spa")
        .map_or_else(|| spa.to_path_buf(), |stripped| spa.with_file_name(stripped))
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
