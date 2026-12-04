use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use thiserror::Error;
use zip::ZipArchive;

#[derive(Debug, Error)]
pub(crate) enum ArchiveError {
    #[error("io error: {0}")]
    Io(#[from] io::Error),

    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("illegal path in archive: {0}")]
    IllegalPath(String),

    #[error("archive limit exceeded: {0}")]
    Limit(String),
}

const MAX_ZIP_ENTRIES: usize = 10_000;
const MAX_ZIP_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
const MAX_TAR_ENTRIES: usize = 10_000;
const MAX_TAR_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TAR_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
const MAX_PATH_BYTES: usize = 512;

pub(crate) fn unzip_file(src: &Path, dest: &Path) -> Result<(), ArchiveError> {
    let file = File::open(src)?;
    let mut archive = ZipArchive::new(file)?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(ArchiveError::Limit(format!(
            "archive has {} entries, maximum is {MAX_ZIP_ENTRIES}",
            archive.len()
        )));
    }

    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let raw_name = entry.name()?.into_owned();
        let safe = safe_relative_path(&raw_name)?;
        if safe.as_os_str().is_empty() {
            if entry.is_dir() {
                continue;
            }
            return Err(ArchiveError::IllegalPath(raw_name));
        }
        let outpath = dest.join(&safe);
        if !outpath.starts_with(dest) {
            return Err(ArchiveError::IllegalPath(raw_name));
        }

        if entry.is_dir() {
            std::fs::create_dir_all(&outpath)?;
            continue;
        }

        if entry.unix_mode().is_some_and(|mode| mode & 0o170_000 == 0o120_000) {
            return Err(ArchiveError::IllegalPath(raw_name));
        }

        let size = entry.size();
        if size > MAX_ZIP_FILE_BYTES {
            return Err(ArchiveError::Limit(format!(
                "entry '{raw_name}' is {size} bytes, maximum is {MAX_ZIP_FILE_BYTES}"
            )));
        }
        total = total
            .checked_add(size)
            .ok_or_else(|| ArchiveError::Limit("archive size overflow".to_string()))?;
        if total > MAX_ZIP_TOTAL_BYTES {
            return Err(ArchiveError::Limit(format!(
                "archive expands to more than {MAX_ZIP_TOTAL_BYTES} bytes"
            )));
        }

        if let Some(parent) = outpath.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = File::create(&outpath)?;
        let written = io::copy(&mut entry.by_ref().take(MAX_ZIP_FILE_BYTES + 1), &mut out)?;
        if written > MAX_ZIP_FILE_BYTES {
            return Err(ArchiveError::Limit(format!(
                "entry '{raw_name}' exceeds {MAX_ZIP_FILE_BYTES} bytes"
            )));
        }
    }

    Ok(())
}

pub(crate) fn untar_zst_bytes(bytes: &[u8], dest: &Path) -> Result<(), ArchiveError> {
    let zst = zstd::Decoder::new(bytes)?;
    let mut archive = tar::Archive::new(zst);
    let mut total = 0u64;

    for (index, entry) in archive.entries()?.enumerate() {
        let mut entry = entry?;
        if index >= MAX_TAR_ENTRIES {
            return Err(ArchiveError::Limit(format!(
                "archive has more than {MAX_TAR_ENTRIES} entries"
            )));
        }

        let entry_type = entry.header().entry_type();
        if !entry_type.is_file() && !entry_type.is_dir() {
            return Err(ArchiveError::IllegalPath(format!(
                "unsupported tar entry type: {entry_type:?}"
            )));
        }

        let path = entry.path()?.into_owned();
        let raw_name = path.to_string_lossy().into_owned();
        let safe = safe_relative_path(&raw_name)?;
        if safe.as_os_str().is_empty() {
            if entry_type.is_dir() {
                continue;
            }
            return Err(ArchiveError::IllegalPath(raw_name));
        }
        let outpath = dest.join(&safe);
        if !outpath.starts_with(dest) {
            return Err(ArchiveError::IllegalPath(raw_name));
        }

        let size = entry.header().size()?;
        if size > MAX_TAR_FILE_BYTES {
            return Err(ArchiveError::Limit(format!(
                "entry '{raw_name}' is {size} bytes, maximum is {MAX_TAR_FILE_BYTES}"
            )));
        }
        total = total
            .checked_add(size)
            .ok_or_else(|| ArchiveError::Limit("archive size overflow".to_string()))?;
        if total > MAX_TAR_TOTAL_BYTES {
            return Err(ArchiveError::Limit(format!(
                "archive expands to more than {MAX_TAR_TOTAL_BYTES} bytes"
            )));
        }

        if !entry.unpack_in(dest)? {
            return Err(ArchiveError::IllegalPath(raw_name));
        }
    }

    Ok(())
}

fn safe_relative_path(name: &str) -> Result<PathBuf, ArchiveError> {
    if name.is_empty() || name.len() > MAX_PATH_BYTES {
        return Err(ArchiveError::IllegalPath(name.to_string()));
    }

    let path = PathBuf::from(name.replace('\\', "/"));

    let mut normalized = PathBuf::new();
    let mut rooted = false;
    for component in path.components() {
        use std::path::Component;
        match component {
            Component::CurDir => {}
            Component::Normal(part) => {
                if rooted {
                    return Err(ArchiveError::IllegalPath(name.to_string()));
                }
                normalized.push(part);
            }
            Component::RootDir => {
                if rooted || !normalized.as_os_str().is_empty() {
                    return Err(ArchiveError::IllegalPath(name.to_string()));
                }
                rooted = true;
            }
            Component::Prefix(_) | Component::ParentDir => {
                return Err(ArchiveError::IllegalPath(name.to_string()));
            }
        }
    }

    Ok(normalized)
}
