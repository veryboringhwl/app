use std::path::Path;

use crate::context::AppContext;
use crate::error::Result;
use crate::fl;

#[derive(Debug, Clone, Copy)]
pub enum ConfigAction {
    Show,
    OpenFolder,
    Print(ConfigPath),
}

/// A path exposed by `spicetify config <name>`.
#[derive(Debug, Clone, Copy)]
pub enum ConfigPath {
    ConfigFile,
    SpicetifyDir,
    SpotifyDataDir,
    SpotifyExec,
    OfflineBnkDir,
}

impl ConfigPath {
    fn resolve(self, ctx: &AppContext) -> &Path {
        match self {
            Self::ConfigFile => &ctx.config_file,
            Self::SpicetifyDir => &ctx.spicetify_dir,
            Self::SpotifyDataDir => &ctx.spotify_data_dir,
            Self::SpotifyExec => &ctx.spotify_exec,
            Self::OfflineBnkDir => &ctx.offline_bnk_dir,
        }
    }
}

#[allow(clippy::unnecessary_wraps)]
pub(crate) fn run(ctx: &AppContext) -> Result<()> {
    tracing::info!("{}", fl!("config-file", path = ctx.config_file.to_string_lossy()));
    tracing::info!("{}", fl!("spicetify-dir", path = ctx.spicetify_dir.to_string_lossy()));
    tracing::info!(
        "{}",
        fl!("config-spotify-data-dir", path = ctx.spotify_data_dir.to_string_lossy())
    );
    tracing::info!("{}", fl!("config-spotify-exec", path = ctx.spotify_exec.to_string_lossy()));
    tracing::info!(
        "{}",
        fl!("config-offline-bnk-dir", path = ctx.offline_bnk_dir.to_string_lossy())
    );
    Ok(())
}

/// Print a single path with no decoration so it can be piped into scripts.
pub(crate) fn print_path(ctx: &AppContext, path: ConfigPath) {
    println!("{}", path.resolve(ctx).display());
}

pub(crate) fn open_folder(ctx: &AppContext) -> Result<()> {
    let path = &ctx.spicetify_dir;
    opener::open(path).map_err(|e| {
        tracing::error!("{}", fl!("config-open-folder-failed", err = e.to_string()));
        anyhow::anyhow!("failed to open Spicetify directory: {e}")
    })?;
    tracing::info!("{}", fl!("config-open-folder", path = path.to_string_lossy()));
    Ok(())
}
