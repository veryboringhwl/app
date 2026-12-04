use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;

static STORE_ID_RE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9._/-]+@[A-Za-z0-9._+-]+$")
        .expect("store id regex is a compile-time constant")
});

#[derive(Debug, Error)]
pub(crate) enum VaultError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("failed to parse vault.json: {0}")]
    Parse(#[from] serde_json::Error),

    #[error("invalid store id `{0}`: expected `module@version` (use `@` separator)")]
    InvalidStoreId(String),

    #[error(
        "invalid store id `{value}`: the {part} must not be empty, absolute, or contain `.`, \
         `..`, `\\`, or `:` path components"
    )]
    UnsafeComponent { part: &'static str, value: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct StoreIdentifier {
    module_identifier: String,
    version: String,
}

impl StoreIdentifier {
    pub(crate) fn new(module_identifier: &str, version: &str) -> Result<Self, VaultError> {
        validate_component("module", module_identifier, true)?;
        validate_component("version", version, false)?;
        Ok(Self { module_identifier: module_identifier.to_string(), version: version.to_string() })
    }

    pub(crate) fn parse(raw: &str) -> Result<Self, VaultError> {
        if !STORE_ID_RE.is_match(raw) {
            return Err(VaultError::InvalidStoreId(raw.to_string()));
        }
        let (module, version) =
            raw.split_once('@').ok_or_else(|| VaultError::InvalidStoreId(raw.to_string()))?;
        Self::new(module, version)
    }

    pub(crate) fn module_identifier(&self) -> &str {
        &self.module_identifier
    }

    pub(crate) fn version(&self) -> &str {
        &self.version
    }

    #[must_use]
    pub(crate) fn store_path(&self, store_root: &Path) -> PathBuf {
        store_root.join(&self.module_identifier).join(&self.version)
    }

    #[must_use]
    pub(crate) fn module_link_path(&self, modules_root: &Path) -> PathBuf {
        modules_root.join(&self.module_identifier)
    }
}

fn validate_component(
    part: &'static str,
    value: &str,
    allow_scoped: bool,
) -> Result<(), VaultError> {
    let reject = || VaultError::UnsafeComponent { part, value: value.to_string() };

    if value.is_empty() || value.contains(['\\', ':', '\0']) {
        return Err(reject());
    }

    let mut segments = 0usize;
    for segment in value.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(reject());
        }
        segments += 1;
    }

    if !allow_scoped && segments != 1 {
        return Err(reject());
    }

    Ok(())
}

impl std::fmt::Display for StoreIdentifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}@{}", self.module_identifier, self.version)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct VersionRecord {
    pub(crate) installed: bool,
    pub(crate) artifacts: Vec<String>,
    pub(crate) checksum: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) dependencies: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ModuleRecord {
    #[serde(rename = "v")]
    pub(crate) versions: BTreeMap<String, VersionRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) enabled: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Vault {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) recommended: Vec<String>,
    pub(crate) modules: BTreeMap<String, ModuleRecord>,
}

impl Vault {
    fn get_module_mut(&mut self, module: &str) -> &mut ModuleRecord {
        self.modules.entry(module.to_string()).or_default()
    }

    pub(crate) fn get_version(&self, id: &StoreIdentifier) -> Option<&VersionRecord> {
        self.modules.get(&id.module_identifier).and_then(|m| m.versions.get(&id.version))
    }

    pub(crate) fn get_version_mut(&mut self, id: &StoreIdentifier) -> Option<&mut VersionRecord> {
        self.modules.get_mut(&id.module_identifier).and_then(|m| m.versions.get_mut(&id.version))
    }

    pub(crate) fn merge_missing_modules(&mut self, other: Self) {
        for (module, entry) in other.modules {
            let _module = self.modules.entry(module).or_insert(entry);
        }
    }

    pub(crate) fn set_version(&mut self, id: &StoreIdentifier, store: VersionRecord) {
        let m = self.get_module_mut(&id.module_identifier);
        drop(m.versions.insert(id.version.clone(), store));
    }
}

pub(crate) fn load(path: &Path) -> Result<Vault, VaultError> {
    if !path.exists() {
        return Ok(Vault::default());
    }
    let raw = std::fs::read_to_string(path)?;
    let v: Vault = serde_json::from_str(&raw)?;
    Ok(v)
}

pub(crate) fn save(path: &Path, vault: &Vault) -> Result<(), VaultError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let serialized = serde_json::to_string_pretty(vault)?;
    let mut file = atomic_write_file::AtomicWriteFile::open(path)?;
    file.write_all(serialized.as_bytes())?;
    file.commit()?;
    Ok(())
}

pub(crate) fn mutate(path: &Path, f: impl FnOnce(&mut Vault) -> bool) -> Result<(), VaultError> {
    let mut v = load(path)?;
    if f(&mut v) {
        save(path, &v)?;
    }
    Ok(())
}

pub(crate) fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    match (semver::Version::parse(left), semver::Version::parse(right)) {
        (Ok(left_version), Ok(right_version)) => {
            left_version.cmp(&right_version).then_with(|| left.cmp(right))
        }
        _ => left.cmp(right),
    }
}
