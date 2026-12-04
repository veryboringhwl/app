use crate::context::{AppContext, Config, RUNTIME_DIRS};
use crate::error::Result;
use crate::fl;
use crate::module::{self, ModulePaths};

pub(crate) fn run(ctx: &AppContext) -> Result<()> {
    let cfg = Config {
        spotify_data_dir: Some(ctx.spotify_data_dir.clone()),
        spotify_exec: Some(ctx.spotify_exec.clone()),
        offline_bnk_dir: Some(ctx.offline_bnk_dir.clone()),
    };
    cfg.save(&ctx.config_file)?;
    if let Err(error) = crate::platform::register_url_scheme() {
        tracing::warn!(%error, "failed to register spicetify:// handler");
    }
    for folder in RUNTIME_DIRS {
        if let Err(e) = std::fs::remove_dir_all(ctx.spicetify_dir.join(folder))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %e, path = %ctx.spicetify_dir.join(folder).display(), "failed to remove directory");
        }
    }

    let paths = ModulePaths::from_spicetify_dir(&ctx.spicetify_dir);
    module::reset_vault(&paths)?;

    tracing::info!("{}", fl!("initialised-spicetify"));
    Ok(())
}
