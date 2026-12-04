use std::collections::BTreeMap;

use serde::Serialize;

use super::Catalog;

#[derive(Debug, Clone, Serialize)]
pub struct CatalogSnapshot {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recommended: Vec<String>,
    pub modules: BTreeMap<String, CatalogModule>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogModule {
    #[serde(rename = "v")]
    pub versions: BTreeMap<String, CatalogVersion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogVersion {
    pub installed: bool,
    pub artifacts: Vec<String>,
    pub checksum: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: BTreeMap<String, String>,
}

impl Catalog {
    #[must_use]
    pub fn snapshot(&self) -> CatalogSnapshot {
        let mut modules = BTreeMap::new();

        for (module, entry) in &self.vault.modules {
            let mut versions = BTreeMap::new();
            for (version, store) in &entry.versions {
                if self.blacklist.blocked(module, version).is_some()
                    || !self.supports_spotify(store)
                {
                    continue;
                }
                drop(versions.insert(
                    version.clone(),
                    CatalogVersion {
                        installed: false,
                        artifacts: store.artifacts.clone(),
                        checksum: store.checksum.clone(),
                        dependencies: store.dependencies.clone(),
                    },
                ));
            }

            if versions.is_empty() {
                continue;
            }

            let enabled =
                entry.enabled.as_ref().filter(|version| versions.contains_key(*version)).cloned();
            drop(modules.insert(module.clone(), CatalogModule { versions, enabled }));
        }

        let recommended =
            self.vault.recommended.iter().filter(|id| modules.contains_key(*id)).cloned().collect();

        CatalogSnapshot { recommended, modules }
    }
}
