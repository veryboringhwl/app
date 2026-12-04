use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSnapshot {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recommended: Vec<String>,
    pub modules: BTreeMap<String, CatalogModule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogModule {
    #[serde(rename = "v")]
    pub versions: BTreeMap<String, CatalogVersion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogVersion {
    pub artifacts: Vec<String>,
    pub checksum: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: BTreeMap<String, String>,
}
