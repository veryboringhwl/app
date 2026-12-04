use std::path::{Path, PathBuf};

use crate::context::AppContext;
use crate::error::Result;
use crate::{fl, util};

pub(crate) fn run(ctx: &AppContext) -> Result<()> {
    run_with(ctx)
}

pub(crate) fn run_auto(ctx: &AppContext) -> Result<()> {
    run_with(ctx)
}

fn run_with(ctx: &AppContext) -> Result<()> {
    std::fs::create_dir_all(&ctx.config_root)?;
    let lock_file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(ctx.config_root.join("apply.lock"))?;
    fs4::FileExt::try_lock(&lock_file)
        .map_err(|_| anyhow::anyhow!("another apply is already running"))?;
    let _lock = lock_file;

    if let Err(error) = crate::platform::register_url_scheme() {
        tracing::warn!(%error, "failed to register spicetify:// handler");
    }
    let dest_apps = ctx.dest_apps_path();
    let spa = ctx.spotify_apps_path().join("xpui.spa");
    let dest_xpui = dest_apps.join("xpui");
    let dest_backup = dest_apps.join("xpui.backup");
    let spa_backup = spa.with_extension("spa.backup");

    if !spa.exists() && dest_xpui.exists() && !spa_backup.exists() {
        return Err(anyhow::anyhow!(fl!("already-applied")));
    }

    if !spa.exists() && !ctx.mirror && spa_backup.exists() {
        tracing::info!("{}", fl!("restoring-spa-backup", path = spa.to_string_lossy()));
        std::fs::rename(&spa_backup, &spa)?;
    }

    std::fs::create_dir_all(&dest_apps)?;

    let tmp = dest_apps.join("xpui.tmp");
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
    link_runtime_dirs(&ctx.config_root, &tmp)?;
    validate_stage(ctx, &tmp)?;

    crate::lifecycle::stop(ctx)?;

    let outcome = commit(ctx, &spa, &spa_backup, &tmp, &dest_xpui, &dest_backup);
    match outcome {
        Ok(()) => {
            if let Err(e) = super::daemon::install() {
                tracing::warn!(error = %e, "failed to install daemon auto-start");
            }

            crate::lifecycle::start(ctx)?;
            tracing::info!("{}", fl!("applied-patches"));
            Ok(())
        }
        Err(error) => {
            tracing::error!(error = %error, "failed to commit patched client");
            if let Err(restore) = restore(ctx, &spa, &spa_backup, &dest_xpui, &dest_backup) {
                tracing::error!(error = %restore, "failed to restore previous client");
            }
            if let Err(start) = crate::lifecycle::start(ctx) {
                tracing::error!(error = %start, "failed to restart Spotify after rollback");
            }
            cleanup_tmp(&tmp);
            Err(error)
        }
    }
}

fn commit(
    ctx: &AppContext,
    spa: &Path,
    spa_backup: &Path,
    tmp: &Path,
    dest_xpui: &Path,
    dest_backup: &Path,
) -> Result<()> {
    if !ctx.mirror && spa.exists() {
        if let Err(e) = std::fs::remove_file(spa_backup)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %e, path = %spa_backup.display(), "failed to remove old spa backup");
        }
        std::fs::rename(spa, spa_backup)
            .map_err(|e| anyhow::anyhow!("failed to backup xpui.spa: {e}"))?;
    }

    if dest_xpui.exists() {
        if let Err(e) = std::fs::remove_dir_all(dest_backup)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %e, path = %dest_backup.display(), "failed to remove old xpui backup");
        }
        std::fs::rename(dest_xpui, dest_backup)
            .map_err(|e| anyhow::anyhow!("failed to backup xpui directory: {e}"))?;
    }

    std::fs::rename(tmp, dest_xpui)
        .map_err(|e| anyhow::anyhow!("failed to install patched xpui directory: {e}"))?;

    if dest_backup.exists()
        && let Err(e) = std::fs::remove_dir_all(dest_backup)
    {
        tracing::warn!(error = %e, path = %dest_backup.display(), "failed to remove xpui backup");
    }

    Ok(())
}

fn restore(
    _ctx: &AppContext,
    spa: &Path,
    spa_backup: &Path,
    dest_xpui: &Path,
    dest_backup: &Path,
) -> Result<()> {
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

fn validate_stage(ctx: &AppContext, tmp: &Path) -> Result<()> {
    let hooks_index = ctx.config_root.join("hooks").join("index.js");
    if !hooks_index.is_file() {
        return Err(anyhow::anyhow!(fl!(
            "hooks-missing",
            path = hooks_index.display().to_string()
        )));
    }

    let index_path = tmp.join("index.html");
    let index = std::fs::read_to_string(&index_path)
        .map_err(|e| anyhow::anyhow!("failed to read {}: {e}", index_path.display()))?;
    if !index.contains("./hooks/index.js") {
        return Err(anyhow::anyhow!("patched index.html does not reference ./hooks/index.js"));
    }

    let modules_path = tmp.join("xpui-modules.js");
    let modules = std::fs::read_to_string(&modules_path)
        .map_err(|e| anyhow::anyhow!("failed to read {}: {e}", modules_path.display()))?;
    if !modules.contains("__webpack_modules__") {
        return Err(anyhow::anyhow!("xpui-modules.js does not contain __webpack_modules__"));
    }

    Ok(())
}

fn cleanup_tmp(tmp: &Path) {
    if let Err(e) = std::fs::remove_dir_all(tmp) {
        tracing::warn!(error = %e, path = %tmp.display(), "failed to clean up temp dir");
    }
}

fn extract_into(spa: &Path, dest: &Path) -> Result<()> {
    if !spa.exists() {
        return Err(anyhow::anyhow!(fl!("xpui-not-found", path = spa.to_string_lossy())));
    }
    util::unzip_file(spa, dest).map_err(|e| anyhow::anyhow!("failed to extract spa: {e}"))?;
    Ok(())
}

fn extract_modules(spotify_data: &Path, offline_bnk_dir: &Path, dest: &Path) -> Result<()> {
    let snapshot = find_snapshot(spotify_data)
        .or_else(|_| find_snapshot(offline_bnk_dir))?
        .ok_or_else(|| anyhow::anyhow!(fl!("snapshot-not-found")))?;

    let data = std::fs::read(&snapshot)?;
    let js =
        util::extract_utf16le_between(&data, "var __webpack_modules__={", "xpui-modules.js.map")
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
    let entry = std::fs::read_dir(dir)?.filter_map(std::io::Result::ok).find(|e| {
        e.file_name().to_str().is_some_and(|n| {
            n.starts_with("v8_context_snapshot")
                && n.len() > 4
                && n[n.len() - 4..].eq_ignore_ascii_case(".bin")
        })
    });
    Ok(entry.map(|e| e.path()))
}

fn patch_index(dest: &Path) -> Result<()> {
    let index = dest.join("index.html");
    let raw = std::fs::read_to_string(&index)?;
    let patched = patch_index_html(&raw)?;
    std::fs::write(&index, patched)?;
    Ok(())
}

fn link_runtime_dirs(config_root: &Path, dest: &Path) -> Result<()> {
    for folder in ["hooks", "modules", "store"] {
        let src = config_root.join(folder);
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
        util::create_dir_link(&src, &dst)?;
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
