use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::module::ModulePaths;
use crate::module::vault::{self, StoreIdentifier, Vault, VersionRecord};

const MODULES_CATALOG_URL: &str =
    "https://raw.githubusercontent.com/veryboringhwl/modules/main/vault.json";
const PKGS_CATALOG_URL: &str =
    "https://raw.githubusercontent.com/veryboringhwl/pkgs/main/vault.json";
const BLACKLIST_URL: &str =
    "https://raw.githubusercontent.com/veryboringhwl/pkgs/main/blacklist.json";
pub const CATALOG_TTL: Duration = Duration::from_mins(5);
const BLACKLIST_CACHE: &str = "blacklist.cache.json";

#[derive(Debug, Clone)]
pub struct Catalog {
    vault: Vault,
    blacklist: Blacklist,
    fetched_at: Instant,
    spotify: semver::Version,
}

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
    pub async fn fetch(spotify: &semver::Version, config_root: &Path) -> Result<Self> {
        let client = crate::http::client(20)?;
        let spotify = semver::Version::new(spotify.major, spotify.minor, spotify.patch);

        let catalog = fetch_vault(&client, MODULES_CATALOG_URL, true)
            .await?
            .ok_or_else(|| anyhow::anyhow!("module catalog not found at {MODULES_CATALOG_URL}"))?;
        let mut vault = catalog;

        if let Some(catalog) = fetch_vault(&client, PKGS_CATALOG_URL, false).await? {
            vault.merge_missing_modules(catalog);
        }

        let blacklist = match fetch_blacklist(&client).await {
            Ok(blacklist) => {
                let path = config_root.join(BLACKLIST_CACHE);
                if let Err(error) = blacklist.save(&path) {
                    tracing::warn!(error = %error, path = %path.display(), "failed to cache module blacklist");
                }
                blacklist
            }
            Err(error) => {
                let path = config_root.join(BLACKLIST_CACHE);
                match Blacklist::load(&path) {
                    Ok(Some(blacklist)) => {
                        tracing::warn!(error = %error, path = %path.display(), "using cached module blacklist");
                        blacklist
                    }
                    Ok(None) => {
                        return Err(error).context(
                            "module blacklist is unavailable and no cached copy exists; refusing \
                             remote installs",
                        );
                    }
                    Err(cache_error) => {
                        return Err(error).context(format!(
                            "module blacklist is unavailable and the cached copy at {} is \
                             unreadable: {cache_error}",
                            path.display()
                        ));
                    }
                }
            }
        };

        Ok(Self { vault, blacklist, fetched_at: Instant::now(), spotify })
    }

    #[must_use]
    pub fn is_stale(&self) -> bool {
        self.fetched_at.elapsed() > CATALOG_TTL
    }

    fn supports_spotify(&self, store: &VersionRecord) -> bool {
        store.dependencies.get("Spotify").is_none_or(|requirement| {
            semver::VersionReq::parse(requirement)
                .is_ok_and(|requirement| requirement.matches(&self.spotify))
        })
    }

    #[must_use]
    pub fn recommended(&self) -> Vec<&str> {
        self.vault
            .recommended
            .iter()
            .filter(|module| self.resolve(module.as_str()).is_ok())
            .map(String::as_str)
            .collect()
    }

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

    pub(crate) fn resolve(&self, raw: &str) -> Result<StoreIdentifier> {
        if raw.contains('@') {
            return Ok(StoreIdentifier::parse(raw)?);
        }

        let module = self.vault.modules.get(raw).ok_or_else(|| {
            anyhow::anyhow!("module '{raw}' has no catalog entry for Spotify {}", self.spotify)
        })?;

        let version = module
            .versions
            .iter()
            .filter(|(version, store)| {
                self.blacklist.blocked(raw, version).is_none() && self.supports_spotify(store)
            })
            .map(|(version, _)| version)
            .max_by(|left, right| compare_versions(left.as_str(), right.as_str()))
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "module '{raw}' has no installable versions for Spotify {}",
                    self.spotify
                )
            })?;

        Ok(StoreIdentifier::new(raw, version)?)
    }

    pub(crate) fn resolve_version(
        &self,
        module: &str,
        requirement: &semver::VersionReq,
    ) -> Result<StoreIdentifier> {
        let entry = self.vault.modules.get(module).ok_or_else(|| {
            anyhow::anyhow!("module '{module}' has no catalog entry for Spotify {}", self.spotify)
        })?;

        let version = entry
            .versions
            .iter()
            .filter(|(version, store)| {
                self.blacklist.blocked(module, version).is_none() && self.supports_spotify(store)
            })
            .filter_map(|(version, _)| {
                semver::Version::parse(version).ok().map(|parsed| (version, parsed))
            })
            .filter(|(_, parsed)| requirement.matches(parsed))
            .max_by(|(left, left_version), (right, right_version)| {
                left_version.cmp(right_version).then_with(|| left.cmp(right))
            })
            .map(|(version, _)| version)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "module '{module}' has no version satisfying '{requirement}' for Spotify {}",
                    self.spotify
                )
            })?;

        Ok(StoreIdentifier::new(module, version)?)
    }

    #[must_use]
    pub(crate) fn version(&self, id: &StoreIdentifier) -> Option<&VersionRecord> {
        self.vault.get_version(id)
    }

    #[must_use]
    pub(crate) fn dependencies(&self, id: &StoreIdentifier) -> BTreeMap<String, String> {
        self.version(id).map_or_default(|store| store.dependencies.clone())
    }

    pub(crate) fn ensure_compatible(&self, id: &StoreIdentifier) -> Result<()> {
        let Some(store) = self.version(id) else {
            return Ok(());
        };
        if self.supports_spotify(store) {
            return Ok(());
        }
        bail!("module '{id}' does not support Spotify {}", self.spotify)
    }

    pub(crate) fn ensure_allowed(&self, id: &StoreIdentifier) -> Result<()> {
        if let Some(entry) = self.blacklist.blocked(id.module_identifier(), id.version()) {
            let reason = entry.reason.trim();
            if reason.is_empty() {
                bail!("module '{id}' is blocked by the registry");
            }
            bail!("module '{id}' is blocked by the registry: {reason}");
        }
        Ok(())
    }

    pub fn enforce_blacklist(&self, config_root: &Path) -> Result<()> {
        let paths = ModulePaths::from_config_root(config_root);
        let vault = vault::load(&paths.vault_path)?;
        let mut removals = Vec::new();
        let mut disables = BTreeSet::new();

        for (module, entry) in &vault.modules {
            for version in entry.versions.keys() {
                let Some(blocked) = self.blacklist.blocked(module, version) else {
                    continue;
                };
                match blocked.action {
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
            crate::module::forget(&paths, &id)?;
        }

        for module in disables {
            crate::module::disable(&paths, &module)?;
        }

        Ok(())
    }
}

fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    match (semver::Version::parse(left), semver::Version::parse(right)) {
        (Ok(left_version), Ok(right_version)) => {
            left_version.cmp(&right_version).then_with(|| left.cmp(right))
        }
        _ => left.cmp(right),
    }
}

async fn fetch_vault(client: &reqwest::Client, url: &str, strict: bool) -> Result<Option<Vault>> {
    let response = client.get(url).send().await.with_context(|| format!("fetching {url}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }

    let response = response.error_for_status().with_context(|| format!("fetching {url}"))?;
    let body = response.text().await.with_context(|| format!("reading {url}"))?;
    let mut vault: Vault = match serde_json::from_str(&body) {
        Ok(vault) => vault,
        Err(error) if !strict => {
            tracing::warn!(url, error = %error, "ignoring malformed optional module catalog");
            return Ok(None);
        }
        Err(error) => return Err(error).with_context(|| format!("parsing {url}")),
    };
    if strict {
        validate_catalog(&vault).with_context(|| format!("validating {url}"))?;
    } else {
        retain_valid(&mut vault);
    }
    Ok(Some(vault))
}

async fn fetch_blacklist(client: &reqwest::Client) -> Result<Blacklist> {
    let response = client.get(BLACKLIST_URL).send().await.context("fetching module blacklist")?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        bail!("module blacklist was not found");
    }

    let response = response.error_for_status().context("fetching module blacklist")?;
    let body = response.text().await.context("reading module blacklist")?;
    serde_json::from_str(&body).context("parsing module blacklist")
}

fn retain_valid(vault: &mut Vault) {
    vault.modules.retain(|module, entry| {
        entry.versions.retain(|version, store| {
            StoreIdentifier::new(module, version).is_ok_and(|id| validate_store(&id, store).is_ok())
        });
        !entry.versions.is_empty()
    });
}

fn validate_catalog(vault: &Vault) -> Result<()> {
    for (module, entry) in &vault.modules {
        for (version, store) in &entry.versions {
            let id = StoreIdentifier::new(module, version)?;
            validate_store(&id, store)?;
        }
    }

    for module in &vault.recommended {
        if !vault.modules.contains_key(module) {
            bail!("catalog recommended entry '{module}' has no module entry");
        }
    }

    Ok(())
}

fn validate_store(id: &StoreIdentifier, store: &VersionRecord) -> Result<()> {
    if store.artifacts.len() != 1 {
        bail!("catalog entry '{id}' must have exactly one artifact");
    }

    let Some(artifact) = store.artifacts.first() else {
        bail!("catalog entry '{id}' has no artifact");
    };
    let url = url::Url::parse(artifact)
        .with_context(|| format!("catalog entry '{id}' has an invalid artifact URL"))?;
    if url.scheme() != "https" {
        bail!("catalog entry '{id}' must use an https artifact URL");
    }
    if let Some(host) = url.host_str()
        && crate::net::is_private_host(host)
    {
        bail!("catalog entry '{id}' points at a private host");
    }

    if store.checksum.len() != 64 || !store.checksum.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("catalog entry '{id}' must have a SHA-256 checksum");
    }

    if let Some(requirement) = store.dependencies.get("Spotify") {
        semver::VersionReq::parse(requirement)
            .with_context(|| {
                format!("catalog entry '{id}' has an invalid Spotify requirement '{requirement}'")
            })
            .map(|_| ())?;
    }

    Ok(())
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
struct Blacklist {
    #[serde(default)]
    modules: BTreeMap<String, BlacklistEntry>,
}

impl Blacklist {
    fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let serialized = serde_json::to_vec_pretty(self)
            .context("failed to serialize module blacklist cache")?;
        let mut file = atomic_write_file::AtomicWriteFile::open(path)?;
        file.write_all(&serialized)?;
        file.commit()?;
        Ok(())
    }

    fn load(path: &Path) -> Result<Option<Self>> {
        let raw = match std::fs::read(path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        serde_json::from_slice(&raw).map(Some).context("failed to parse module blacklist cache")
    }

    fn blocked(&self, module: &str, version: &str) -> Option<&BlacklistEntry> {
        let entry = self.modules.get(module)?;
        let all_versions = entry
            .versions
            .as_ref()
            .is_none_or(|versions| versions.iter().any(|item| item == "*" || item == version));
        all_versions.then_some(entry)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct BlacklistEntry {
    #[serde(default)]
    versions: Option<Vec<String>>,
    action: BlacklistAction,
    #[serde(default)]
    reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum BlacklistAction {
    Disable,
    Remove,
}
