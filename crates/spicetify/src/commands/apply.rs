use std::path::{Path, PathBuf};

use crate::archive::unzip_file;
use crate::context::{AppContext, RUNTIME_DIRS};
use crate::daemon_control::DaemonAutostart;
use crate::error::Result;
use crate::fl;
use crate::link::create_dir_link;
use crate::spotify::{lifecycle, scan, xpui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyOutcome {
    Applied,
    AlreadyApplied,
}

pub fn run(ctx: &AppContext) -> Result<()> {
    match run_with(ctx)? {
        ApplyOutcome::Applied => {
            if let Err(error) = DaemonAutostart::create().install() {
                tracing::warn!(error = %error, "failed to install daemon auto-start");
            }
            Ok(())
        }
        ApplyOutcome::AlreadyApplied => Err(anyhow::anyhow!(fl!("already-applied"))),
    }
}

pub fn run_with(ctx: &AppContext) -> Result<ApplyOutcome> {
    std::fs::create_dir_all(&ctx.spicetify_dir)?;
    let lock_file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(ctx.spicetify_dir.join("apply.lock"))?;
    fs4::FileExt::try_lock(&lock_file)
        .map_err(|_| anyhow::anyhow!("another apply is already running"))?;
    let _lock = lock_file;

    let dest_apps = ctx.spotify_apps_path();
    let spa = xpui::packed(&dest_apps);
    let dest_xpui = xpui::unpacked(&dest_apps);
    let dest_backup = xpui::unpacked_backup(&dest_apps);
    let spa_backup = xpui::packed_backup(&dest_apps);

    if !spa.exists() && dest_xpui.exists() {
        return Ok(ApplyOutcome::AlreadyApplied);
    }

    std::fs::create_dir_all(&dest_apps)?;

    let tmp = xpui::staging(&dest_apps);
    if tmp.exists() {
        cleanup_tmp(&tmp);
    }

    tracing::info!(
        "{}",
        fl!("extracting-spa", src = spa.to_string_lossy(), dest = tmp.to_string_lossy())
    );

    extract_into(&spa, &tmp)?;
    patch_index(&tmp)?;
    extract_modules(&ctx.spotify_data_dir, &ctx.offline_bnk_dir, &tmp)?;
    link_runtime_dirs(&ctx.spicetify_dir, &tmp)?;

    lifecycle::stop(ctx)?;

    let outcome = commit(&spa, &spa_backup, &tmp, &dest_xpui, &dest_backup);
    match outcome {
        Ok(()) => {
            lifecycle::start(ctx)?;
            tracing::info!("{}", fl!("applied-patches"));
            Ok(ApplyOutcome::Applied)
        }
        Err(error) => {
            tracing::error!(error = %error, "failed to commit patched client");
            if let Err(restore) = restore(&spa, &spa_backup, &dest_xpui, &dest_backup) {
                tracing::error!(error = %restore, "failed to restore previous client");
            }
            if let Err(start) = lifecycle::start(ctx) {
                tracing::error!(error = %start, "failed to restart Spotify after rollback");
            }
            cleanup_tmp(&tmp);
            Err(error)
        }
    }
}

fn commit(
    spa: &Path,
    spa_backup: &Path,
    tmp: &Path,
    dest_xpui: &Path,
    dest_backup: &Path,
) -> Result<()> {
    if spa.exists() {
        if let Err(error) = std::fs::remove_file(spa_backup)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %error, path = %spa_backup.display(), "failed to remove old spa backup");
        }
        std::fs::rename(spa, spa_backup)
            .map_err(|error| anyhow::anyhow!("failed to backup xpui.spa: {error}"))?;
    }

    if dest_xpui.exists() {
        if let Err(error) = std::fs::remove_dir_all(dest_backup)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %error, path = %dest_backup.display(), "failed to remove old xpui backup");
        }
        std::fs::rename(dest_xpui, dest_backup)
            .map_err(|error| anyhow::anyhow!("failed to backup xpui directory: {error}"))?;
    }

    std::fs::rename(tmp, dest_xpui)
        .map_err(|error| anyhow::anyhow!("failed to install patched xpui directory: {error}"))?;

    if dest_backup.exists()
        && let Err(error) = std::fs::remove_dir_all(dest_backup)
    {
        tracing::warn!(error = %error, path = %dest_backup.display(), "failed to remove xpui backup");
    }

    Ok(())
}

fn restore(spa: &Path, spa_backup: &Path, dest_xpui: &Path, dest_backup: &Path) -> Result<()> {
    if dest_backup.exists() {
        if dest_xpui.exists() {
            std::fs::remove_dir_all(dest_xpui)?;
        }
        std::fs::rename(dest_backup, dest_xpui)?;
    }

    if !spa.exists() && spa_backup.exists() {
        std::fs::rename(spa_backup, spa)?;
    }

    Ok(())
}

fn cleanup_tmp(tmp: &Path) {
    if let Err(error) = std::fs::remove_dir_all(tmp) {
        tracing::warn!(error = %error, path = %tmp.display(), "failed to clean up temp dir");
    }
}

fn extract_into(spa: &Path, dest: &Path) -> Result<()> {
    if !spa.exists() {
        return Err(anyhow::anyhow!(fl!("xpui-not-found", path = spa.to_string_lossy())));
    }
    unzip_file(spa, dest).map_err(|error| anyhow::anyhow!("failed to extract spa: {error}"))?;
    Ok(())
}

fn extract_modules(spotify_data: &Path, offline_bnk_dir: &Path, dest: &Path) -> Result<()> {
    let snapshot = find_snapshot(spotify_data)
        .or_else(|_| find_snapshot(offline_bnk_dir))?
        .ok_or_else(|| anyhow::anyhow!(fl!("snapshot-not-found")))?;

    let data = std::fs::read(&snapshot)?;
    let js =
        scan::extract_utf16le_between(&data, "var __webpack_modules__={", "xpui-modules.js.map")
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "could not locate xpui-modules.js.map markers in v8 snapshot at {}",
                    snapshot.display()
                )
            })?;
    std::fs::write(dest.join("xpui-modules.js"), &js)?;
    Ok(())
}

fn find_snapshot(dir: &Path) -> Result<Option<PathBuf>> {
    let entry = std::fs::read_dir(dir)?.filter_map(std::io::Result::ok).find(|entry| {
        entry.file_name().to_str().is_some_and(|name| {
            name.starts_with("v8_context_snapshot")
                && name.len() > 4
                && name[name.len() - 4..].eq_ignore_ascii_case(".bin")
        })
    });
    Ok(entry.map(|entry| entry.path()))
}

fn patch_index(dest: &Path) -> Result<()> {
    let index = dest.join("index.html");
    let raw = std::fs::read_to_string(&index)?;
    let patched = patch_index_html(&raw)?;
    std::fs::write(&index, patched)?;
    Ok(())
}

fn link_runtime_dirs(spicetify_dir: &Path, dest: &Path) -> Result<()> {
    for folder in RUNTIME_DIRS {
        let src = spicetify_dir.join(folder);
        let dst = dest.join(folder);
        tracing::info!(
            "{}",
            fl!("linking-dir", dst = dst.to_string_lossy(), src = src.to_string_lossy())
        );
        if !src.exists() {
            std::fs::create_dir_all(&src)?;
        }
        if dst.exists() {
            std::fs::remove_dir_all(&dst)?;
        }
        create_dir_link(&src, &dst)?;
    }
    Ok(())
}

fn patch_index_html(input: &str) -> Result<String> {
    let app_version = env!("CARGO_PKG_VERSION");
    let target = r#"<script defer="defer" src="/xpui-snapshot.js"></script>"#;
    let version_script =
        format!(r#"<script>globalThis.__SPICETIFY_APP_VERSION__="{app_version}";</script>"#);
    let hooks_script = r#"<script type="module" src="./hooks/index.js"></script>"#;
    let replacement = format!("{version_script}{hooks_script}");
    let idx = input.find(target).ok_or_else(|| anyhow::anyhow!(fl!("index-patch-not-found")))?;
    Ok(format!("{}{}{}", &input[..idx], replacement, &input[idx + target.len()..]))
}
