mod blacklist;
mod snapshot;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};

pub(crate) use self::blacklist::BlacklistAction;
pub use self::snapshot::{CatalogModule, CatalogSnapshot, CatalogVersion};

use self::blacklist::{BLACKLIST_CACHE, Blacklist, fetch_blacklist};
use crate::context::AppContext;
use crate::error::Result;
use crate::module::vault::{StoreIdentifier, Vault, VersionRecord, compare_versions};

const MODULES_CATALOG_URL: &str =
    "https://raw.githubusercontent.com/veryboringhwl/modules/main/vault.json";
const PKGS_CATALOG_URL: &str =
    "https://raw.githubusercontent.com/veryboringhwl/pkgs/main/vault.json";
pub const CATALOG_TTL: Duration = Duration::from_mins(5);

#[derive(Debug, Clone)]
pub struct Catalog {
    vault: Vault,
    blacklist: Blacklist,
    fetched_at: Instant,
    spotify: semver::Version,
}

impl Catalog {
    pub async fn fetch(spotify: &semver::Version, spicetify_dir: &Path) -> Result<Self> {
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
                let path = spicetify_dir.join(BLACKLIST_CACHE);
                if let Err(error) = blacklist.save(&path) {
                    tracing::warn!(error = %error, path = %path.display(), "failed to cache module blacklist");
                }
                blacklist
            }
            Err(error) => {
                let path = spicetify_dir.join(BLACKLIST_CACHE);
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
    pub(crate) fn recommended(&self) -> Vec<&str> {
        self.vault
            .recommended
            .iter()
            .filter(|module| self.resolve(module.as_str()).is_ok())
            .map(String::as_str)
            .collect()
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
            let reason = entry.reason().trim();
            if reason.is_empty() {
                bail!("module '{id}' is blocked by the registry");
            }
            bail!("module '{id}' is blocked by the registry: {reason}");
        }
        Ok(())
    }

    pub(crate) fn blocked_action(&self, module: &str, version: &str) -> Option<BlacklistAction> {
        self.blacklist.blocked(module, version).map(blacklist::BlacklistEntry::action)
    }
}

pub(crate) fn fetch_blocking(ctx: &AppContext) -> Result<Catalog> {
    let version = crate::platform::detect_spotify_version(&ctx.spotify_exec)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| anyhow::anyhow!("failed to create async runtime: {error}"))?;
    runtime.block_on(Catalog::fetch(&version, &ctx.spicetify_dir))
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
