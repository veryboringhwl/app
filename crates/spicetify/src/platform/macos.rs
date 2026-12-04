use std::path::{Path, PathBuf};

pub(crate) fn spicetify_dir() -> PathBuf {
    super::base_dirs().config_dir().join("spicetify")
}

pub(crate) const fn spotify_binary_name() -> &'static str {
    "Spotify"
}

pub(crate) fn spotify_data_dir() -> PathBuf {
    PathBuf::from("/Applications/Spotify.app/Contents/Resources")
}

pub(crate) fn spotify_exec() -> PathBuf {
    spotify_data_dir()
        .parent()
        .expect("Spotify data directory always has a Contents parent")
        .join("MacOS")
        .join(spotify_binary_name())
}

pub(crate) fn offline_bnk_dir() -> PathBuf {
    super::base_dirs().data_dir().join("Spotify").join("PersistentCache")
}

pub(crate) fn portable_spicetify_dir() -> Option<PathBuf> {
    None
}

#[allow(clippy::unnecessary_wraps, reason = "matches the cross-platform registration API")]
pub(crate) fn register_url_scheme() -> crate::error::Result<()> {
    Ok(())
}

pub(crate) fn unregister_url_scheme() {}

pub(super) fn detect_version(exec_path: &Path) -> crate::error::Result<String> {
    let app_base = exec_path.parent().and_then(|p| p.parent()).and_then(|p| p.parent());

    if let Some(bundle) = app_base
        && bundle.extension().is_some_and(|extension| extension == "app")
    {
        let output = super::command("mdls")
            .args(["-name", "kMDItemVersion", "-raw", &bundle.to_string_lossy()])
            .output()
            .map_err(|error| anyhow::anyhow!("failed to run mdls: {error}"))?;
        if output.status.success() {
            let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !version.is_empty() {
                return Ok(version);
            }
        }
    }

    let output = super::command("sh")
        .args([
            "-c",
            "defaults read /Applications/Spotify.app/Contents/Info CFBundleShortVersionString",
        ])
        .output()
        .map_err(|error| anyhow::anyhow!("failed to read Info.plist: {error}"))?;

    if output.status.success() {
        let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !version.is_empty() {
            return Ok(version);
        }
    }

    Err(anyhow::anyhow!("unable to detect Spotify version on macOS"))
}
