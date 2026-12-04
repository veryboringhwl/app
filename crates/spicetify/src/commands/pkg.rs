use crate::context::AppContext;
use crate::error::Result;
use crate::fl;
use crate::module::{Catalog, ModuleService, StoreIdentifier, fetch_blocking};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CascadeHint {
    Cli,
    Wire,
}

impl CascadeHint {
    const fn text(self) -> &'static str {
        match self {
            Self::Cli => "--cascade",
            Self::Wire => "cascade=true",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PkgActionName {
    Install,
    InstallEnable,
    Enable,
    Disable,
    Uninstall,
    Forget,
}

impl PkgActionName {
    pub const NAMES: &str = "install, install-enable, enable, disable, uninstall, forget";

    #[must_use]
    pub fn names_with_restart() -> String {
        format!("{}, restart", Self::NAMES)
    }

    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "install" => Some(Self::Install),
            "install-enable" => Some(Self::InstallEnable),
            "enable" => Some(Self::Enable),
            "disable" => Some(Self::Disable),
            "uninstall" => Some(Self::Uninstall),
            "forget" => Some(Self::Forget),
            _ => None,
        }
    }

    #[must_use]
    pub const fn needs_catalog(self) -> bool {
        matches!(self, Self::Install | Self::InstallEnable | Self::Enable)
    }

    #[must_use]
    pub fn with_params(self, id: String, cascade: bool) -> PkgAction {
        match self {
            Self::Install => PkgAction::Install { id },
            Self::InstallEnable => PkgAction::InstallEnable { id },
            Self::Enable => PkgAction::Enable { id },
            Self::Disable => PkgAction::Disable { id, cascade },
            Self::Uninstall => PkgAction::Uninstall { id, cascade },
            Self::Forget => PkgAction::Forget { id, cascade },
        }
    }
}

#[derive(Debug, Clone)]
pub enum PkgAction {
    InstallFromSource { id: String, source: String },
    Install { id: String },
    InstallEnable { id: String },
    Enable { id: String },
    Disable { id: String, cascade: bool },
    Uninstall { id: String, cascade: bool },
    Forget { id: String, cascade: bool },
}

impl PkgAction {
    const fn needs_catalog(&self) -> bool {
        matches!(self, Self::Install { .. } | Self::InstallEnable { .. } | Self::Enable { .. })
    }
}

pub fn run(ctx: &AppContext, action: &PkgAction) -> Result<()> {
    run_with(ctx, action, None, CascadeHint::Cli)
}

pub fn run_with(
    ctx: &AppContext,
    action: &PkgAction,
    catalog: Option<&Catalog>,
    hint: CascadeHint,
) -> Result<()> {
    let owned_catalog =
        if action.needs_catalog() && catalog.is_none() { Some(fetch_blocking(ctx)?) } else { None };
    let catalog = catalog.or(owned_catalog.as_ref());
    let service = ModuleService::new(&ctx.spicetify_dir);

    match action {
        PkgAction::InstallFromSource { id, source } => {
            service.install_from_source(id, source)?;
            tracing::info!("{}", fl!("module-installed"));
            Ok(())
        }
        PkgAction::Install { id } => {
            let catalog = require_catalog(catalog)?;
            service.install(catalog, id)
        }
        PkgAction::InstallEnable { id } => {
            let catalog = require_catalog(catalog)?;
            service.install_and_enable(catalog, id)
        }
        PkgAction::Enable { id } => {
            let catalog = require_catalog(catalog)?;
            let id = StoreIdentifier::parse(id)?;
            catalog.ensure_allowed(&id)?;
            catalog.ensure_compatible(&id)?;
            service.enable(&id.to_string())
        }
        PkgAction::Disable { id, cascade } => match service.disable(id, *cascade)? {
            crate::module::DisableOutcome::Disabled => Ok(()),
            crate::module::DisableOutcome::ConfirmationRequired { dependants } => {
                anyhow::bail!(
                    "disabling '{id}' will also disable: {}; confirm with {}",
                    dependants.join(", "),
                    hint.text()
                )
            }
        },
        PkgAction::Uninstall { id, cascade } => {
            let id = StoreIdentifier::parse(id)?;
            match service.uninstall(&id, *cascade)? {
                crate::module::DisableOutcome::Disabled => Ok(()),
                crate::module::DisableOutcome::ConfirmationRequired { dependants } => {
                    anyhow::bail!(
                        "uninstalling '{id}' will also disable: {}; confirm with {}",
                        dependants.join(", "),
                        hint.text()
                    )
                }
            }
        }
        PkgAction::Forget { id, cascade } => {
            let id = StoreIdentifier::parse(id)?;
            match service.forget(&id, *cascade)? {
                crate::module::DisableOutcome::Disabled => Ok(()),
                crate::module::DisableOutcome::ConfirmationRequired { dependants } => {
                    anyhow::bail!(
                        "forgetting '{id}' will also disable: {}; confirm with {}",
                        dependants.join(", "),
                        hint.text()
                    )
                }
            }
        }
    }
}

fn require_catalog(catalog: Option<&Catalog>) -> Result<&Catalog> {
    catalog.ok_or_else(|| anyhow::anyhow!("module catalog is not available"))
}
