use crate::context::AppContext;
use crate::error::Result;
use crate::module::{ModuleService, fetch_blocking};

pub(crate) fn run(ctx: &AppContext) -> Result<()> {
    let catalog = fetch_blocking(ctx)?;
    ModuleService::new(&ctx.spicetify_dir).install_recommended(&catalog)
}
