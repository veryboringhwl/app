use url::Url;

use super::pkg::{self, PkgActionName};
use crate::context::AppContext;
use crate::error::Result;
use crate::spotify::lifecycle;

pub(crate) fn run(ctx: &AppContext, uri: &str) -> Result<()> {
    let url = Url::parse(uri).map_err(|_| anyhow::anyhow!("invalid protocol URI"))?;
    if url.scheme() != "spicetify" {
        anyhow::bail!("unsupported scheme");
    }

    let Some(action_name) = url.host_str().filter(|host| !host.is_empty()) else {
        anyhow::bail!("missing action; expected spicetify://<action>");
    };

    let action = if action_name == "restart" {
        None
    } else {
        Some(PkgActionName::parse(action_name).ok_or_else(|| {
            anyhow::anyhow!(
                "unknown action '{action_name}'; expected one of: {}",
                PkgActionName::names_with_restart()
            )
        })?)
    };

    if url.query_pairs().any(|(key, _)| key == "artifacts") {
        anyhow::bail!(
            "artifact URLs are not accepted by spicetify:// links; use a catalog module id"
        );
    }

    let Some(action) = action else {
        return lifecycle::restart(ctx);
    };

    let id = require_param(&url, "id")?;
    let cascade = url.query_pairs().any(|(key, value)| key == "cascade" && value == "true");
    pkg::run(ctx, &action.with_params(id, cascade))
}

fn require_param(url: &Url, key: &str) -> Result<String> {
    url.query_pairs()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.into_owned())
        .ok_or_else(|| anyhow::anyhow!("missing '{key}' query parameter"))
}
