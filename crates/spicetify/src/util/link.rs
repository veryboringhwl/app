use std::path::Path;

use crate::error::Result;

pub(crate) fn create_dir_link(target: &Path, link: &Path) -> Result<()> {
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent)?;
    }

    replace_existing_link(link)?;

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)?;
        Ok(())
    }
    #[cfg(windows)]
    {
        junction::create(target, link)
            .map_err(|error| anyhow::anyhow!("failed to create module link: {error}"))?;
        Ok(())
    }
}

fn replace_existing_link(link: &Path) -> Result<()> {
    match std::fs::symlink_metadata(link) {
        Ok(metadata) if metadata.file_type().is_symlink() => remove_dir_link(link),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(windows)]
pub(crate) fn remove_dir_link(link: &Path) -> Result<()> {
    match std::fs::remove_dir(link) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(anyhow::anyhow!("failed to remove module link: {error}")),
    }
}

#[cfg(not(windows))]
pub(crate) fn remove_dir_link(link: &Path) -> Result<()> {
    match std::fs::remove_file(link) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::IsADirectory => {
            std::fs::remove_dir_all(link).map_err(Into::into)
        }
        Err(error) => Err(error.into()),
    }
}
