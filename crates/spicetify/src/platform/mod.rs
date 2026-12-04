use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod imp;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod imp;

#[cfg(windows)]
pub fn command(program: impl AsRef<OsStr>) -> std::process::Command {
    use std::os::windows::process::CommandExt;

    use windows::Win32::System::Threading::CREATE_NO_WINDOW;

    let mut command = std::process::Command::new(program);
    let _ = command.creation_flags(CREATE_NO_WINDOW.0);
    command
}

#[cfg(not(windows))]
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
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

#[must_use]
pub fn default_spicetify_config_dir() -> PathBuf {
    imp::portable_config_dir().unwrap_or_else(imp::spicetify_config_dir)
}

#[must_use]
pub fn default_spotify_data_dir() -> PathBuf {
    imp::spotify_data_dir()
}

#[must_use]
pub fn default_spotify_exec() -> PathBuf {
    imp::spotify_exec()
}

#[must_use]
pub fn coerce_spotify_exec_path(raw: &Path) -> PathBuf {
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
pub fn default_offline_bnk_dir() -> PathBuf {
    imp::offline_bnk_dir()
}

pub fn register_url_scheme() -> crate::error::Result<()> {
    imp::register_url_scheme()
}

pub fn unregister_url_scheme() {
    imp::unregister_url_scheme();
}
