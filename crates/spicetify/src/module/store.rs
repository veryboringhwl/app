use std::collections::BTreeMap;
use std::fs;
use std::net::ToSocketAddrs;
use std::path::{Path, PathBuf};

use crate::error::Result;
use crate::fl;
use crate::module::ModulePaths;
use crate::module::vault::{self, StoreIdentifier, Vault, VersionRecord};

pub(crate) fn reset_vault(paths: &ModulePaths) -> Result<()> {
    fs::create_dir_all(paths.vault_path.parent().expect("vault_path always has a parent"))?;
    vault::save(&paths.vault_path, &Vault::default())?;
    Ok(())
}

pub(crate) fn upsert_version(
    paths: &ModulePaths,
    id: &StoreIdentifier,
    mut record: VersionRecord,
) -> Result<()> {
    vault::mutate(&paths.vault_path, |vault| {
        if record.checksum.trim().is_empty()
            && let Some(existing) = vault.get_version_mut(id)
        {
            record.checksum.clone_from(&existing.checksum);
        }
        vault.set_version(id, record);
        true
    })?;
    Ok(())
}

pub(crate) fn install(paths: &ModulePaths, id: &StoreIdentifier) -> Result<()> {
    let mut record = vault::load(&paths.vault_path)?
        .get_version(id)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!(fl!("missing-store", id = id.to_string())))?;
    let artifact = record
        .artifacts
        .first()
        .cloned()
        .ok_or_else(|| anyhow::anyhow!(fl!("store-no-artifacts")))?;
    let destination = id.store_path(&paths.store_root);

    if is_remote_artifact(&artifact) {
        let bytes = download_module(&artifact, id, &mut record)?;
        activate_module(id, &destination, &bytes)?;
    } else {
        crate::link::create_dir_link(Path::new(&artifact), &destination)?;
    }

    match read_dependencies(&destination) {
        Ok(dependencies) => record.dependencies = dependencies,
        Err(error) => {
            record.installed = false;
            if let Err(save) = upsert_version(paths, id, record) {
                tracing::warn!(error = %save, "failed to record the failed install");
            }
            remove_artifacts(paths, id);
            return Err(error);
        }
    }
    record.installed = true;
    upsert_version(paths, id, record)?;
    Ok(())
}

fn download_module(
    artifact: &str,
    id: &StoreIdentifier,
    record: &mut VersionRecord,
) -> Result<Vec<u8>> {
    let parsed = url::Url::parse(artifact)
        .map_err(|error| anyhow::anyhow!("invalid artifact URL for {id}: {error}"))?;
    let host =
        parsed.host_str().ok_or_else(|| anyhow::anyhow!("artifact URL for {id} has no host"))?;
    let port = parsed.port_or_known_default().unwrap_or(443);
    let addresses: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|error| anyhow::anyhow!("failed to resolve artifact host for {id}: {error}"))?
        .collect();
    let Some(address) = addresses.first().copied() else {
        return Err(anyhow::anyhow!("artifact host for {id} resolved to no addresses"));
    };
    if addresses.iter().any(|address| crate::net::is_private_ip(address.ip())) {
        return Err(anyhow::anyhow!("artifact host for {id} resolves to a private address"));
    }

    let client = crate::http::blocking_client_for(host, address)
        .map_err(|error| anyhow::anyhow!("failed to build HTTP client: {error}"))?;
    let response = client
        .get(artifact)
        .send()
        .map_err(|error| anyhow::anyhow!("{}: {error}", fl!("proxy-request-failed")))?;
    let bytes = response
        .bytes()
        .map_err(|error| anyhow::anyhow!("{}: {error}", fl!("proxy-request-failed")))?;

    let digest = crate::hash::sha256_hex(&bytes);
    let expected = record.checksum.trim().to_ascii_lowercase();
    if expected.is_empty() {
        tracing::warn!(
            module = %id,
            artifact = %artifact,
            sha256 = %digest,
            "module artifact has no published checksum; recording the downloaded digest"
        );
        record.checksum.clone_from(&digest);
    } else if digest != expected {
        return Err(anyhow::anyhow!(
            "checksum mismatch for {id}: expected {expected}, downloaded {digest}"
        ));
    }

    Ok(bytes.to_vec())
}

fn activate_module(id: &StoreIdentifier, destination: &Path, bytes: &[u8]) -> Result<()> {
    let parent = destination.parent().expect("store path always has a parent");
    let staging = parent.join(format!(".{}.staging", id.version()));
    let backup = parent.join(format!(".{}.backup", id.version()));

    if let Err(error) = fs::remove_dir_all(&staging)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        return Err(anyhow::anyhow!("failed to clean module staging directory: {error}"));
    }
    fs::create_dir_all(&staging)?;

    let archive_path = staging.join("artifact.zip");
    fs::write(&archive_path, bytes)?;
    if let Err(error) = crate::archive::unzip_file(&archive_path, &staging) {
        if let Err(cleanup) = fs::remove_dir_all(&staging) {
            tracing::warn!(error = %cleanup, path = %staging.display(), "failed to clean module staging directory");
        }
        return Err(error.into());
    }
    if let Err(error) = fs::remove_file(&archive_path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(error = %error, "failed to clean up downloaded zip");
    }

    if !staging.join("metadata.json").is_file() {
        if let Err(error) = fs::remove_dir_all(&staging) {
            tracing::warn!(error = %error, path = %staging.display(), "failed to remove invalid staging directory");
        }
        return Err(anyhow::anyhow!("module artifact {id} does not contain metadata.json"));
    }

    if let Err(error) = fs::remove_dir_all(&backup)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        if let Err(cleanup) = fs::remove_dir_all(&staging) {
            tracing::warn!(error = %cleanup, path = %staging.display(), "failed to clean module staging directory");
        }
        return Err(anyhow::anyhow!("failed to clean module backup directory: {error}"));
    }

    let had_destination = destination.exists();
    if had_destination {
        fs::rename(destination, &backup)?;
    }

    if let Err(error) = fs::rename(&staging, destination) {
        if had_destination && let Err(restore) = fs::rename(&backup, destination) {
            tracing::error!(error = %restore, "failed to restore module after install failure");
        }
        return Err(anyhow::anyhow!("failed to activate module {id}: {error}"));
    }

    if had_destination && let Err(error) = fs::remove_dir_all(&backup) {
        tracing::warn!(error = %error, path = %backup.display(), "failed to remove module backup");
    }

    Ok(())
}

pub(crate) fn disable(paths: &ModulePaths, module_identifier: &str) -> Result<()> {
    let mut vault = vault::load(&paths.vault_path)?;
    let Some(module) = vault.modules.get_mut(module_identifier) else {
        return Ok(());
    };

    if module.enabled.is_none() {
        return Ok(());
    }

    module.enabled = None;
    remove_module_link(paths, module_identifier);
    vault::save(&paths.vault_path, &vault)?;
    Ok(())
}

fn remove_module_link(paths: &ModulePaths, module_identifier: &str) {
    let link = paths.modules_root.join(module_identifier);
    if let Err(error) = crate::link::remove_dir_link(&link) {
        tracing::warn!(error = %error, path = %link.display(), "failed to remove link");
    }

    let mut parent = link.parent();
    while let Some(dir) = parent {
        if dir == paths.modules_root {
            break;
        }
        if fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_none()) {
            if let Err(error) = fs::remove_dir(dir) {
                tracing::warn!(error = %error, path = %dir.display(), "failed to remove empty scope directory");
            }
        } else {
            break;
        }
        parent = dir.parent();
    }
}

fn clear_enabled(paths: &ModulePaths, id: &StoreIdentifier, enabled: &mut Option<String>) -> bool {
    if enabled.as_deref() != Some(id.version()) {
        return false;
    }

    *enabled = None;
    remove_module_link(paths, id.module_identifier());
    true
}

fn remove_artifacts(paths: &ModulePaths, id: &StoreIdentifier) {
    let path = id.store_path(&paths.store_root);
    if let Err(error) = fs::remove_dir_all(&path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(error = %error, path = %path.display(), "failed to remove module artifacts");
    }
}

pub(crate) fn enable(paths: &ModulePaths, id: &StoreIdentifier) -> Result<()> {
    let mut vault = vault::load(&paths.vault_path)?;
    let Some(module) = vault.modules.get_mut(id.module_identifier()) else {
        return Err(anyhow::anyhow!(fl!("missing-store", id = id.to_string())));
    };
    if !module.versions.contains_key(id.version()) {
        return Err(anyhow::anyhow!(fl!("missing-store", id = id.to_string())));
    }
    if module.enabled.as_deref() == Some(id.version()) {
        return Ok(());
    }

    module.enabled = Some(id.version().to_string());
    crate::link::create_dir_link(
        &id.store_path(&paths.store_root),
        &id.module_link_path(&paths.modules_root),
    )?;
    vault::save(&paths.vault_path, &vault)?;
    Ok(())
}

pub(crate) fn uninstall(paths: &ModulePaths, id: &StoreIdentifier) -> Result<()> {
    vault::mutate(&paths.vault_path, |vault| {
        let Some(module) = vault.modules.get_mut(id.module_identifier()) else {
            return false;
        };

        let changed = clear_enabled(paths, id, &mut module.enabled);
        let uninstalled = if let Some(version) = module.versions.get_mut(id.version()) {
            version.installed = false;
            true
        } else {
            false
        };
        changed || uninstalled
    })?;
    remove_artifacts(paths, id);
    Ok(())
}

pub(crate) fn forget(paths: &ModulePaths, id: &StoreIdentifier) -> Result<()> {
    vault::mutate(&paths.vault_path, |vault| {
        let Some(module) = vault.modules.get_mut(id.module_identifier()) else {
            return false;
        };

        let changed = clear_enabled(paths, id, &mut module.enabled);
        let removed = module.versions.remove(id.version()).is_some();
        if module.versions.is_empty() {
            drop(vault.modules.remove(id.module_identifier()));
        }
        changed || removed
    })?;
    remove_artifacts(paths, id);
    Ok(())
}

fn read_dependencies(dir: &Path) -> Result<BTreeMap<String, String>> {
    let metadata_path = dir.join("metadata.json");
    let raw = fs::read_to_string(&metadata_path)
        .map_err(|error| anyhow::anyhow!("failed to read {}: {error}", metadata_path.display()))?;
    let metadata: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|error| anyhow::anyhow!("failed to parse {}: {error}", metadata_path.display()))?;

    Ok(metadata.get("dependencies").and_then(serde_json::Value::as_object).map_or_default(
        |object| {
            object
                .iter()
                .filter_map(|(module, range)| {
                    range.as_str().map(|range| (module.clone(), range.to_string()))
                })
                .collect()
        },
    ))
}

fn is_remote_artifact(artifact: &str) -> bool {
    url::Url::parse(artifact).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

pub(crate) fn normalize_url(raw: &str) -> Result<String> {
    if is_remote_artifact(raw) {
        return Ok(raw.to_string());
    }
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        return Ok(path.to_string_lossy().to_string());
    }
    let absolute = std::env::current_dir()?.join(&path);
    Ok(absolute.to_string_lossy().to_string())
}
