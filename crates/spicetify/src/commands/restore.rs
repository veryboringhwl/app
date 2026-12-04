use crate::context::AppContext;
use crate::daemon_control::{DaemonAutostart, shutdown_daemon};
use crate::error::Result;
use crate::fl;
use crate::spotify::{lifecycle, xpui};

pub(crate) fn run(ctx: &AppContext) -> Result<()> {
    restore_stock(ctx)
}

pub(crate) fn restore_stock(ctx: &AppContext) -> Result<()> {
    shutdown_daemon();
    DaemonAutostart::create().uninstall();

    if !has_spa_backups(ctx)? {
        tracing::info!("{}", fl!("already-stock"));
        return Ok(());
    }

    lifecycle::stop(ctx)?;

    let apps = ctx.spotify_apps_path();
    let mut found = 0usize;

    for entry in std::fs::read_dir(&apps)? {
        let entry = entry?;
        let path = entry.path();
        if !xpui::is_packed_backup(&path) {
            continue;
        }
        found += 1;
        let spa = xpui::restore_target(&path);
        let unpacked = xpui::unpacked_for(&spa);

        if let Err(error) = std::fs::remove_dir_all(&unpacked)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %error, path = %unpacked.display(), "failed to remove directory");
        }

        if let Err(error) = std::fs::rename(&path, &spa) {
            tracing::error!(
                path = %path.display(),
                error = %error,
                "{}",
                fl!("failed-restore-backup", path = path.to_string_lossy(), err = error.to_string())
            );
            return Err(anyhow::anyhow!("failed to restore {}: {error}", path.display()));
        }
    }

    if found == 0 {
        return Err(anyhow::anyhow!(fl!("already-stock")));
    }

    lifecycle::start(ctx)?;

    tracing::info!("{}", fl!("restored-stock"));
    Ok(())
}

fn has_spa_backups(ctx: &AppContext) -> Result<bool> {
    let apps = ctx.spotify_apps_path();
    let dir = match std::fs::read_dir(&apps) {
        Ok(dir) => dir,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    for entry in dir {
        let entry = entry?;
        if xpui::is_packed_backup(&entry.path()) {
            return Ok(true);
        }
    }
    Ok(false)
}
