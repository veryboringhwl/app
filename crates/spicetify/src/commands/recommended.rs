use anyhow::bail;

use crate::context::AppContext;
use crate::error::Result;
use crate::module::ModuleService;

pub(crate) fn run(ctx: &AppContext) -> Result<()> {
    let catalog = super::protocol::fetch_catalog(ctx)?;
    if catalog.recommended().is_empty() {
        bail!("the module catalog has no recommended modules for this Spotify build");
    }

    ModuleService::new(&ctx.config_root).install_recommended(&catalog)
}
