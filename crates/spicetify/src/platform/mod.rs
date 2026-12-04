use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod imp;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod imp;

/// A compiled regular expression used to extract a Spotify version from
/// platform-specific version output.
pub(super) static VERSION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+\.\d+\.\d+)").expect("valid regex"));

#[cfg(windows)]
pub(crate) fn command(program: impl AsRef<OsStr>) -> std::process::Command {
    use std::os::windows::process::CommandExt;

    use windows::Win32::System::Threading::CREATE_NO_WINDOW;

    let mut command = std::process::Command::new(program);
    let _ = command.creation_flags(CREATE_NO_WINDOW.0);
    command
}

#[cfg(not(windows))]
pub(crate) fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    std::process::Command::new(program)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BinaryIdentity {
    pub(crate) original_filename: Option<String>,
    pub(crate) file_description: Option<String>,
    pub(crate) product_name: Option<String>,
}

#[cfg(windows)]
pub(crate) fn binary_identity(path: &Path) -> Option<BinaryIdentity> {
    imp::binary_identity(path)
}

#[cfg(not(windows))]
pub(crate) fn binary_identity(_path: &Path) -> Option<BinaryIdentity> {
    None
}

#[cfg(windows)]
pub(crate) fn spotify_update_active() -> bool {
    imp::spotify_update_active()
}

#[cfg(not(windows))]
pub(crate) fn spotify_update_active() -> bool {
    false
}

pub(super) fn base_dirs() -> directories::BaseDirs {
    directories::BaseDirs::new().expect("unable to determine user directories")
}

#[must_use]
pub fn default_spicetify_dir() -> PathBuf {
    imp::portable_spicetify_dir().unwrap_or_else(imp::spicetify_dir)
}

#[cfg(target_os = "macos")]
#[must_use]
pub(crate) fn default_spotify_data_dir(_exec: &Path) -> PathBuf {
    imp::spotify_data_dir()
}

#[cfg(not(target_os = "macos"))]
#[must_use]
pub(crate) fn default_spotify_data_dir(exec: &Path) -> PathBuf {
    exec.parent().map_or_else(imp::spotify_data_dir, Path::to_path_buf)
}

#[must_use]
pub(crate) fn default_spotify_exec() -> PathBuf {
    imp::spotify_exec()
}

#[must_use]
pub(crate) fn coerce_spotify_exec_path(raw: &Path) -> PathBuf {
    let binary = imp::spotify_binary_name();
    if raw.is_file() {
        return raw.to_path_buf();
    }
    if raw.is_dir() {
        return raw.join(binary);
    }
    if raw.file_name().is_some_and(|n| n == OsStr::new(binary)) {
        return raw.to_path_buf();
    }
    raw.join(binary)
}

#[must_use]
pub(crate) fn default_offline_bnk_dir() -> PathBuf {
    imp::offline_bnk_dir()
}

#[must_use]
pub(crate) fn spotify_apps_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("Apps")
}

pub(crate) fn register_url_scheme() -> crate::error::Result<()> {
    imp::register_url_scheme()
}

pub(crate) fn unregister_url_scheme() {
    imp::unregister_url_scheme();
}

/// Detect the installed Spotify version from the platform's executable metadata.
pub fn detect_spotify_version(exec: &Path) -> crate::error::Result<semver::Version> {
    let raw = imp::detect_version(exec)?;
    let version = sanitize_version(&raw);
    semver::Version::parse(&version)
        .map_err(|error| anyhow::anyhow!("failed to parse Spotify version '{version}': {error}"))
}

fn sanitize_version(raw: &str) -> String {
    VERSION_RE
        .captures(raw)
        .and_then(|captures| captures.get(1).map(|value| value.as_str().to_string()))
        .unwrap_or_else(|| raw.trim().to_string())
}
