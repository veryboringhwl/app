mod catalog;
mod resolve;
mod service;
mod store;
mod vault;

pub use catalog::{CATALOG_TTL, Catalog, CatalogModule, CatalogSnapshot, CatalogVersion};
pub use service::{DisableOutcome, ModuleService, ModuleUpdate};

pub(crate) use catalog::fetch_blocking;
pub(crate) use store::reset_vault;
pub(crate) use vault::StoreIdentifier;

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub(crate) struct ModulePaths {
    pub(crate) vault_path: PathBuf,
    pub(crate) store_root: PathBuf,
    pub(crate) modules_root: PathBuf,
}

impl ModulePaths {
    pub(crate) fn from_spicetify_dir(root: &Path) -> Self {
        Self {
            vault_path: root.join("modules").join("vault.json"),
            store_root: root.join("store"),
            modules_root: root.join("modules"),
        }
    }
}
