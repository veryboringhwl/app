use std::collections::BTreeSet;
use std::path::Path;

use anyhow::anyhow;
use serde::Serialize;

use crate::error::Result;
use crate::module::catalog::{BlacklistAction, Catalog};
use crate::module::store;
use crate::module::vault::{self, StoreIdentifier, VersionRecord};
use crate::module::{ModulePaths, resolve};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModuleUpdate {
    pub id: String,
    pub current: String,
    pub target: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisableOutcome {
    Disabled,
    ConfirmationRequired { dependants: Vec<String> },
}

pub struct ModuleService {
    paths: ModulePaths,
}

impl ModuleService {
    pub fn new(spicetify_dir: &Path) -> Self {
        Self { paths: ModulePaths::from_spicetify_dir(spicetify_dir) }
    }

    pub fn install(&self, catalog: &Catalog, request: &str) -> Result<()> {
        self.apply_install(catalog, request, false)
    }

    pub fn install_and_enable(&self, catalog: &Catalog, request: &str) -> Result<()> {
        self.apply_install(catalog, request, true)
    }

    fn apply_install(&self, catalog: &Catalog, request: &str, enable: bool) -> Result<()> {
        let vault = vault::load(&self.paths.vault_path)?;
        let plan = resolve::install_plan(catalog, &vault, request)?;

        for id in &plan.installs {
            self.install_entry(catalog, id)?;
        }

        if enable {
            for id in &plan.enables {
                store::enable(&self.paths, id)?;
            }
        }

        Ok(())
    }

    pub fn install_from_source(&self, id_str: &str, source: &str) -> Result<()> {
        let id = StoreIdentifier::parse(id_str)?;
        let normalized = store::normalize_url(source)?;
        store::upsert_version(
            &self.paths,
            &id,
            VersionRecord {
                installed: false,
                artifacts: vec![normalized],
                checksum: String::new(),
                ..VersionRecord::default()
            },
        )?;
        store::install(&self.paths, &id)
    }

    pub fn install_recommended(&self, catalog: &Catalog) -> Result<()> {
        let recommended = catalog.recommended();
        if recommended.is_empty() {
            anyhow::bail!("the module catalog has no recommended modules for this Spotify build");
        }

        for module_name in recommended {
            self.install_and_enable(catalog, module_name)?;
        }

        Ok(())
    }

    pub fn updates(&self, catalog: &Catalog) -> Result<Vec<ModuleUpdate>> {
        let vault = vault::load(&self.paths.vault_path)?;
        let targets = resolve::update_plan(catalog, &vault)?;

        Ok(targets
            .into_iter()
            .map(|target| {
                let module = target.module_identifier().to_string();
                let current = resolve::installed_target(&vault, &module)
                    .map_or_else(|_| String::new(), |id| id.version().to_string());
                let enabled =
                    vault.modules.get(&module).is_some_and(|entry| entry.enabled.is_some());

                ModuleUpdate { id: module, current, target: target.version().to_string(), enabled }
            })
            .collect())
    }

    pub fn update_all(&self, catalog: &Catalog) -> Result<Vec<ModuleUpdate>> {
        let updates = self.updates(catalog)?;

        for update in &updates {
            let id = StoreIdentifier::new(&update.id, &update.target)?;
            if !vault::load(&self.paths.vault_path)?
                .get_version(&id)
                .is_some_and(|version| version.installed)
            {
                self.install_entry(catalog, &id)?;
            }
            if update.enabled {
                store::enable(&self.paths, &id)?;
            }
        }

        Ok(updates)
    }

    pub fn enable(&self, request: &str) -> Result<()> {
        let vault = vault::load(&self.paths.vault_path)?;
        let plan = resolve::enable_plan(&vault, request)?;

        for id in plan {
            store::enable(&self.paths, &id)?;
        }

        Ok(())
    }

    pub fn disable_plan(&self, request: &str) -> Result<Vec<String>> {
        let vault = vault::load(&self.paths.vault_path)?;
        let target = request.split_once('@').map_or(request, |(module, _)| module);
        Ok(resolve::disable_plan(&vault, target).dependants)
    }

    pub fn disable(&self, request: &str, cascade: bool) -> Result<DisableOutcome> {
        let vault = vault::load(&self.paths.vault_path)?;
        let target = request.split_once('@').map_or(request, |(module, _)| module);
        let plan = resolve::disable_plan(&vault, target);

        if !plan.dependants.is_empty() && !cascade {
            return Ok(DisableOutcome::ConfirmationRequired { dependants: plan.dependants });
        }

        for module in plan.dependants {
            store::disable(&self.paths, &module)?;
        }
        store::disable(&self.paths, target)?;

        Ok(DisableOutcome::Disabled)
    }

    pub(crate) fn uninstall(&self, id: &StoreIdentifier, cascade: bool) -> Result<DisableOutcome> {
        match self.disable(id.module_identifier(), cascade)? {
            DisableOutcome::Disabled => {
                store::uninstall(&self.paths, id)?;
                Ok(DisableOutcome::Disabled)
            }
            outcome @ DisableOutcome::ConfirmationRequired { .. } => Ok(outcome),
        }
    }

    pub(crate) fn forget(&self, id: &StoreIdentifier, cascade: bool) -> Result<DisableOutcome> {
        match self.disable(id.module_identifier(), cascade)? {
            DisableOutcome::Disabled => {
                store::forget(&self.paths, id)?;
                Ok(DisableOutcome::Disabled)
            }
            outcome @ DisableOutcome::ConfirmationRequired { .. } => Ok(outcome),
        }
    }

    pub fn enforce_blacklist(&self, catalog: &Catalog) -> Result<()> {
        let vault = vault::load(&self.paths.vault_path)?;
        let mut removals = Vec::new();
        let mut disables = BTreeSet::new();

        for (module, entry) in &vault.modules {
            for version in entry.versions.keys() {
                let Some(action) = catalog.blocked_action(module, version) else {
                    continue;
                };
                match action {
                    BlacklistAction::Remove => {
                        removals.push(StoreIdentifier::new(module, version)?);
                    }
                    BlacklistAction::Disable => {
                        if entry.enabled.as_deref() == Some(version.as_str()) {
                            let inserted = disables.insert(module.clone());
                            if inserted {
                                tracing::debug!(%module, "queued module for blacklist disable");
                            }
                        }
                    }
                }
            }
        }

        for id in removals {
            store::forget(&self.paths, &id)?;
        }

        for module in disables {
            store::disable(&self.paths, &module)?;
        }

        Ok(())
    }

    fn install_entry(&self, catalog: &Catalog, id: &StoreIdentifier) -> Result<()> {
        catalog.ensure_allowed(id)?;

        let version = catalog
            .version(id)
            .cloned()
            .ok_or_else(|| anyhow!("module '{id}' has no catalog entry for this Spotify build"))?;
        let store = VersionRecord {
            installed: false,
            artifacts: version.artifacts,
            checksum: version.checksum,
            dependencies: version.dependencies,
        };

        let existed = vault::load(&self.paths.vault_path)?.get_version(id).is_some();
        store::upsert_version(&self.paths, id, store)?;

        match store::install(&self.paths, id) {
            Ok(()) => Ok(()),
            Err(error) => {
                if !existed && let Err(cleanup) = store::forget(&self.paths, id) {
                    tracing::warn!(error = %cleanup, "failed to roll back catalog entry for {id}");
                }
                Err(error)
            }
        }
    }
}

impl std::fmt::Debug for ModuleService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModuleService").field("paths", &self.paths).finish()
    }
}
