use super::{ChecksumSource, SyncTarget};
use crate::context::AppContext;
use crate::error::Result;
use crate::{fl, hooks, util};

pub(crate) fn run(ctx: &AppContext, target: &SyncTarget) -> Result<()> {
    let (url, checksum, allow_unsigned) = resolve_target(ctx, target)?;
    let bytes = download_and_verify(&url, checksum.as_ref(), allow_unsigned)?;
    install_hooks(ctx, &bytes)?;
    tracing::info!("{}", fl!("hooks-updated"));
    Ok(())
}

fn resolve_target(
    ctx: &AppContext,
    target: &SyncTarget,
) -> Result<(String, Option<ChecksumSource>, bool)> {
    match target {
        SyncTarget::Auto => {
            let sets = hooks::manifest::fetch_hook_sets()
                .map_err(|e| anyhow::anyhow!("failed to fetch available hook sets: {e}"))?;
            if sets.is_empty() {
                anyhow::bail!("no hook sets available");
            }
            let resolved = hooks::resolve_hook_sets(sets, ctx);

            if let Some(ref version) = resolved.spotify_version {
                tracing::info!("detected Spotify {version}");
            } else {
                tracing::warn!("unable to detect Spotify version");
            }

            if resolved.matching.is_empty() {
                let version = resolved
                    .spotify_version
                    .map_or_else(|| "unknown".to_string(), |v| v.to_string());
                anyhow::bail!("no hook set supports Spotify {version}");
            }

            let set = resolved.best_match().expect("matching is non-empty");
            tracing::info!("using hook set v{} ({})", set.hooks_version, set.display_label());
            let checksum = set.checksum_url.clone().map(ChecksumSource::Url).ok_or_else(|| {
                anyhow::anyhow!(
                    "hook set v{} has no SHA-256 checksum; refusing to install it",
                    set.hooks_version
                )
            })?;
            Ok((set.download_url, Some(checksum), false))
        }
        SyncTarget::Url { url, checksum, allow_unsigned } => {
            Ok((url.clone(), checksum.clone(), *allow_unsigned))
        }
    }
}

fn download_and_verify(
    url: &str,
    checksum: Option<&ChecksumSource>,
    allow_unsigned: bool,
) -> Result<Vec<u8>> {
    require_https(url, allow_unsigned, "hooks archive")?;
    let client = hooks::blocking_client();
    let bytes = client
        .get(url)
        .send()
        .map_err(|e| anyhow::anyhow!("{}", fl!("proxy-request-failed")).context(e))?
        .bytes()
        .map_err(|e| anyhow::anyhow!("{}", fl!("proxy-request-failed")).context(e))?;

    let expected = match checksum {
        Some(ChecksumSource::Value(value)) => Some(value.clone()),
        Some(ChecksumSource::Url(checksum_url)) => {
            require_https(checksum_url, allow_unsigned, "hooks checksum")?;
            let body = client
                .get(checksum_url)
                .send()
                .map_err(|e| anyhow::anyhow!("failed to download hooks checksum: {e}"))?
                .text()
                .map_err(|e| anyhow::anyhow!("failed to read hooks checksum: {e}"))?;
            Some(body)
        }
        None => None,
    };

    match expected {
        Some(expected) => {
            let expected = expected.split_whitespace().next().unwrap_or_default();
            let actual = util::sha256_hex(&bytes);
            if !expected.eq_ignore_ascii_case(&actual) {
                anyhow::bail!("hooks checksum mismatch: expected {expected}, downloaded {actual}");
            }
        }
        None if !allow_unsigned => {
            anyhow::bail!("refusing to install unsigned hooks; pass --unsafe-url to override")
        }
        None => {
            tracing::warn!("installing hooks without a checksum because --unsafe-url was passed");
        }
    }

    Ok(bytes.to_vec())
}

fn install_hooks(ctx: &AppContext, bytes: &[u8]) -> Result<()> {
    let hooks = ctx.config_root.join("hooks");
    let staging = ctx.config_root.join("hooks.staging");
    let backup = ctx.config_root.join("hooks.backup");

    if let Err(e) = std::fs::remove_dir_all(&staging)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(anyhow::anyhow!("failed to clean hooks staging directory: {e}"));
    }
    util::untar_zst_bytes(bytes, &staging)?;

    if !staging.join("index.js").is_file() {
        if let Err(cleanup) = std::fs::remove_dir_all(&staging) {
            tracing::warn!(error = %cleanup, path = %staging.display(), "failed to clean hooks staging directory");
        }
        anyhow::bail!("hooks archive does not contain index.js");
    }

    if let Err(e) = std::fs::remove_dir_all(&backup)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        if let Err(cleanup) = std::fs::remove_dir_all(&staging) {
            tracing::warn!(error = %cleanup, path = %staging.display(), "failed to clean hooks staging directory");
        }
        return Err(anyhow::anyhow!("failed to clean hooks backup directory: {e}"));
    }

    let had_hooks = hooks.exists();
    if had_hooks {
        std::fs::rename(&hooks, &backup)
            .map_err(|e| anyhow::anyhow!("failed to move existing hooks aside: {e}"))?;
    }

    if let Err(e) = std::fs::rename(&staging, &hooks) {
        if had_hooks && let Err(restore) = std::fs::rename(&backup, &hooks) {
            tracing::error!(error = %restore, "failed to restore hooks after install failure");
        }
        return Err(anyhow::anyhow!("failed to activate hooks: {e}"));
    }

    if had_hooks && let Err(e) = std::fs::remove_dir_all(&backup) {
        tracing::warn!(error = %e, path = %backup.display(), "failed to remove hooks backup");
    }

    Ok(())
}

fn require_https(url: &str, allow_unsigned: bool, what: &str) -> Result<()> {
    let parsed =
        url::Url::parse(url).map_err(|e| anyhow::anyhow!("invalid {what} URL '{url}': {e}"))?;
    if parsed.scheme() != "https" && !allow_unsigned {
        anyhow::bail!("{what} URL must use https: {url}");
    }
    Ok(())
}
