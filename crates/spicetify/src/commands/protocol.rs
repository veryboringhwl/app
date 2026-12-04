use url::Url;

use crate::context::AppContext;
use crate::error::Result;
use crate::module::catalog::Catalog;
use crate::module::{self, DisableOutcome, ModuleService, StoreIdentifier};

#[derive(Debug)]
pub struct Request {
    id: String,
    action: Action,
    query: Vec<(String, String)>,
}

impl Request {
    pub fn parse(frame: &str) -> Result<Self> {
        let url = Url::parse(frame).map_err(|_| anyhow::anyhow!("invalid protocol URI"))?;
        if url.scheme() != "spicetify" {
            anyhow::bail!("unsupported scheme");
        }
        if url.host_str().is_some() {
            anyhow::bail!("daemon frames use spicetify:<request-id>:<action>, not spicetify://");
        }

        let Some((id, name)) = url.path().split_once(':') else {
            anyhow::bail!("missing request id; expected spicetify:<request-id>:<action>");
        };
        if id.is_empty() {
            anyhow::bail!("missing request id; expected spicetify:<request-id>:<action>");
        }

        let action = Action::parse(name).ok_or_else(|| {
            anyhow::anyhow!("unknown action '{name}'; expected one of: {}", Action::names())
        })?;
        let query =
            url.query_pairs().map(|(key, value)| (key.into_owned(), value.into_owned())).collect();

        Ok(Self { id: id.to_string(), action, query })
    }

    #[must_use]
    pub const fn needs_catalog(&self) -> bool {
        self.action.needs_catalog()
    }

    #[must_use]
    pub fn success_frame(&self) -> String {
        self.frame(true)
    }

    #[must_use]
    pub fn failure_frame(&self) -> String {
        self.frame(false)
    }

    pub fn execute(&self, ctx: &AppContext, catalog: Option<&Catalog>) -> Result<()> {
        perform(ctx, catalog, self.action, &self.query, Transport::Wire)
    }

    fn frame(&self, ok: bool) -> String {
        format!("spicetify:{}:{}", self.id, u8::from(ok))
    }
}

pub fn handle_link(ctx: &AppContext, uri: &str) -> Result<()> {
    let url = Url::parse(uri).map_err(|_| anyhow::anyhow!("invalid protocol URI"))?;
    let action = link_action(&url)?;

    if url.query_pairs().any(|(key, _)| key == "artifacts") {
        anyhow::bail!(
            "artifact URLs are not accepted by spicetify:// links; use a catalog module id"
        );
    }

    let query = url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect::<Vec<_>>();

    execute(ctx, action, &query, Transport::Cli)
}

pub(crate) fn execute(
    ctx: &AppContext,
    action: Action,
    query: &[(String, String)],
    transport: Transport,
) -> Result<()> {
    let catalog = if action.needs_catalog() { Some(fetch_catalog(ctx)?) } else { None };
    perform(ctx, catalog.as_ref(), action, query, transport)
}

fn link_action(uri: &Url) -> Result<Action> {
    if uri.scheme() != "spicetify" {
        anyhow::bail!("unsupported scheme");
    }

    let Some(name) = uri.host_str().filter(|host| !host.is_empty()) else {
        anyhow::bail!("missing action; expected spicetify://<action>");
    };

    Action::parse(name).ok_or_else(|| {
        anyhow::anyhow!("unknown action '{name}'; expected one of: {}", Action::names())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Install,
    InstallEnable,
    Enable,
    Disable,
    Uninstall,
    Forget,
    Restart,
}

const ACTIONS: &[(&str, Action)] = &[
    ("install", Action::Install),
    ("install-enable", Action::InstallEnable),
    ("enable", Action::Enable),
    ("disable", Action::Disable),
    ("uninstall", Action::Uninstall),
    ("forget", Action::Forget),
    ("restart", Action::Restart),
];

impl Action {
    fn parse(name: &str) -> Option<Self> {
        ACTIONS.iter().find(|(known, _)| *known == name).map(|(_, action)| *action)
    }

    fn names() -> String {
        ACTIONS.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ")
    }

    const fn needs_catalog(self) -> bool {
        matches!(self, Self::Install | Self::InstallEnable | Self::Enable)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Transport {
    Wire,
    Cli,
}

impl Transport {
    const fn cascade_hint(self) -> &'static str {
        match self {
            Self::Wire => "cascade=true",
            Self::Cli => "--cascade",
        }
    }
}

pub(crate) fn fetch_catalog(ctx: &AppContext) -> Result<Catalog> {
    let version = crate::hooks::version_detect::detect_spotify_version(ctx)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| anyhow::anyhow!("failed to create async runtime: {error}"))?;
    runtime.block_on(Catalog::fetch(&version, &ctx.config_root))
}

fn perform(
    ctx: &AppContext,
    catalog: Option<&Catalog>,
    action: Action,
    query: &[(String, String)],
    transport: Transport,
) -> Result<()> {
    let service = ModuleService::new(&ctx.config_root);
    let paths = module::ModulePaths::from_config_root(&ctx.config_root);

    match action {
        Action::Install => {
            let catalog =
                catalog.ok_or_else(|| anyhow::anyhow!("module catalog is not available"))?;
            let raw = require_param(query, "id")?;
            service.install(catalog, &raw)
        }
        Action::InstallEnable => {
            let catalog =
                catalog.ok_or_else(|| anyhow::anyhow!("module catalog is not available"))?;
            let raw = require_param(query, "id")?;
            service.install_and_enable(catalog, &raw)
        }
        Action::Enable => {
            let catalog =
                catalog.ok_or_else(|| anyhow::anyhow!("module catalog is not available"))?;
            let id = require_id(query)?;
            catalog.ensure_allowed(&id)?;
            catalog.ensure_compatible(&id)?;
            service.enable(&id.to_string())
        }
        Action::Disable => {
            let raw = require_param(query, "id")?;
            let cascade = query.iter().any(|(key, value)| key == "cascade" && value == "true");
            match service.disable(&raw, cascade)? {
                DisableOutcome::Disabled => Ok(()),
                DisableOutcome::ConfirmationRequired { dependants } => {
                    anyhow::bail!(
                        "disabling '{raw}' will also disable: {}; confirm with {}",
                        dependants.join(", "),
                        transport.cascade_hint()
                    )
                }
            }
        }
        Action::Uninstall => {
            let id = require_id(query)?;
            let cascade = query.iter().any(|(key, value)| key == "cascade" && value == "true");
            match service.disable(id.module_identifier(), cascade)? {
                DisableOutcome::Disabled => {}
                DisableOutcome::ConfirmationRequired { dependants } => {
                    anyhow::bail!(
                        "uninstalling '{id}' will also disable: {}; confirm with {}",
                        dependants.join(", "),
                        transport.cascade_hint()
                    )
                }
            }
            module::uninstall(&paths, &id)?;
            Ok(())
        }
        Action::Forget => {
            let id = require_id(query)?;
            let cascade = query.iter().any(|(key, value)| key == "cascade" && value == "true");
            match service.disable(id.module_identifier(), cascade)? {
                DisableOutcome::Disabled => {}
                DisableOutcome::ConfirmationRequired { dependants } => {
                    anyhow::bail!(
                        "forgetting '{id}' will also disable: {}; confirm with {}",
                        dependants.join(", "),
                        transport.cascade_hint()
                    )
                }
            }
            module::forget(&paths, &id)?;
            Ok(())
        }
        Action::Restart => {
            crate::lifecycle::restart(ctx)?;
            Ok(())
        }
    }
}

fn require_id(query: &[(String, String)]) -> Result<StoreIdentifier> {
    let raw = require_param(query, "id")?;
    Ok(StoreIdentifier::parse(&raw)?)
}

fn require_param(query: &[(String, String)], key: &str) -> Result<String> {
    query
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.clone())
        .ok_or_else(|| anyhow::anyhow!("missing '{key}' query parameter"))
}
