use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};

use crate::error::Result;

pub(crate) const BLACKLIST_URL: &str =
    "https://raw.githubusercontent.com/veryboringhwl/pkgs/main/blacklist.json";
pub(crate) const BLACKLIST_CACHE: &str = "blacklist.cache.json";

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub(crate) struct Blacklist {
    #[serde(default)]
    modules: BTreeMap<String, BlacklistEntry>,
}

impl Blacklist {
    pub(crate) fn save(&self, path: &Path) -> Result<()> {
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

    pub(crate) fn load(path: &Path) -> Result<Option<Self>> {
        let raw = match std::fs::read(path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        serde_json::from_slice(&raw).map(Some).context("failed to parse module blacklist cache")
    }

    pub(crate) fn blocked(&self, module: &str, version: &str) -> Option<&BlacklistEntry> {
        let entry = self.modules.get(module)?;
        let all_versions = entry
            .versions
            .as_ref()
            .is_none_or(|versions| versions.iter().any(|item| item == "*" || item == version));
        all_versions.then_some(entry)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct BlacklistEntry {
    #[serde(default)]
    versions: Option<Vec<String>>,
    action: BlacklistAction,
    #[serde(default)]
    reason: String,
}

impl BlacklistEntry {
    pub(crate) const fn action(&self) -> BlacklistAction {
        self.action
    }

    pub(crate) fn reason(&self) -> &str {
        &self.reason
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum BlacklistAction {
    Disable,
    Remove,
}

pub(crate) async fn fetch_blacklist(client: &reqwest::Client) -> Result<Blacklist> {
    let response = client.get(BLACKLIST_URL).send().await.context("fetching module blacklist")?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        bail!("module blacklist was not found");
    }

    let response = response.error_for_status().context("fetching module blacklist")?;
    let body = response.text().await.context("reading module blacklist")?;
    serde_json::from_str(&body).context("parsing module blacklist")
}
