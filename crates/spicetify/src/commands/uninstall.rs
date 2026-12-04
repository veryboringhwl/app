use std::path::Path;

use crate::context::{AppContext, RUNTIME_DIRS};
use crate::error::Result;
use crate::fl;
use crate::platform;

pub(crate) fn run(ctx: &AppContext) -> Result<()> {
    super::restore::restore_stock(ctx)?;
    platform::unregister_url_scheme();

    for folder in RUNTIME_DIRS {
        remove_path(&ctx.spicetify_dir.join(folder))?;
    }
    for entry in ["blacklist.cache.json", "apply.lock", "spicetify-daemon.lock", ".updates"] {
        remove_path(&ctx.spicetify_dir.join(entry))?;
    }
    remove_path(&ctx.config_file)?;
    remove_daemon_logs(ctx)?;

    if ctx.spicetify_dir.is_dir()
        && std::fs::read_dir(&ctx.spicetify_dir).is_ok_and(|mut entries| entries.next().is_none())
        && let Err(error) = std::fs::remove_dir(&ctx.spicetify_dir)
    {
        tracing::debug!(
            error = %error,
            path = %ctx.spicetify_dir.display(),
            "failed to remove empty Spicetify directory"
        );
    }

    tracing::info!("{}", fl!("uninstalled-spicetify"));
    Ok(())
}

fn remove_daemon_logs(ctx: &AppContext) -> Result<()> {
    let entries = match std::fs::read_dir(&ctx.spicetify_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };

    for entry in entries {
        let entry = entry?;
        if entry.file_name().to_str().is_some_and(|name| name.starts_with("daemon.log")) {
            remove_path(&entry.path())?;
        }
    }
    Ok(())
}

fn remove_path(path: &Path) -> Result<()> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };

    if metadata.is_dir() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    Ok(())
}
