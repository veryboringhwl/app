use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use tracing;

#[allow(unsafe_code)]
pub(crate) fn binary_identity(path: &Path) -> Option<super::BinaryIdentity> {
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW};
    use windows::core::PCWSTR;

    let filename: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(filename.as_ptr()), None) };
    if size == 0 {
        return None;
    }

    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(PCWSTR(filename.as_ptr()), None, size, data.as_mut_ptr().cast()) }
        .ok()?;

    let (translation_ptr, translation_len) = query(&data, "\\VarFileInfo\\Translation")?;
    let translations = unsafe {
        std::slice::from_raw_parts(translation_ptr.cast::<u16>(), translation_len as usize / 2)
    };
    let language = *translations.first()?;
    let code_page = *translations.get(1)?;

    let string = |name: &str| {
        let sub = format!("\\StringFileInfo\\{language:04x}{code_page:04x}\\{name}");
        let (ptr, len) = query(&data, &sub)?;
        let chars = unsafe { std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize) };
        Some(String::from_utf16_lossy(chars).trim_end_matches('\0').to_string())
    };

    Some(super::BinaryIdentity {
        original_filename: string("OriginalFilename"),
        file_description: string("FileDescription"),
        product_name: string("ProductName"),
    })
}

#[allow(unsafe_code)]
fn query(data: &[u8], sub: &str) -> Option<(*mut core::ffi::c_void, u32)> {
    use windows::Win32::Storage::FileSystem::VerQueryValueW;
    use windows::core::PCWSTR;

    let sub: Vec<u16> = sub.encode_utf16().chain(Some(0)).collect();
    let mut ptr = std::ptr::null_mut();
    let mut len = 0u32;
    let block: *const core::ffi::c_void = data.as_ptr().cast();
    let ok = unsafe {
        VerQueryValueW(
            block,
            PCWSTR(sub.as_ptr()),
            std::ptr::from_mut(&mut ptr),
            std::ptr::from_mut(&mut len),
        )
    };
    (ok.as_bool() && !ptr.is_null()).then_some((ptr, len))
}

#[allow(unsafe_code)]
pub(crate) fn spotify_update_active() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    use windows::core::w;

    let exists = |name: windows::core::PCWSTR| match unsafe {
        OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name)
    } {
        Ok(handle) => {
            if let Err(error) = unsafe { CloseHandle(handle) } {
                tracing::debug!(%error, "failed to close update mutex handle");
            }
            true
        }
        Err(_) => false,
    };

    exists(w!("Spotify Update Started Mutex"))
        || exists(w!("Spotify Update Started Interactive Mutex"))
}

fn base_dirs() -> directories::BaseDirs {
    directories::BaseDirs::new().expect("unable to determine user directories")
}

struct SpotifyPackage {
    family_name: String,
    install_location: PathBuf,
}

static SPOTIFY_PACKAGE: LazyLock<Option<SpotifyPackage>> = LazyLock::new(|| {
    let output = match super::command("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "$p=Get-AppxPackage -Name 'SpotifyAB.SpotifyMusic'; if($p){$p.InstallLocation; \
             $p.PackageFamilyName}",
        ])
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            tracing::warn!("failed to run Get-AppxPackage: {e}");
            return None;
        }
    };

    if !output.status.success() {
        tracing::debug!("Get-AppxPackage exited with non-zero status");
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut lines = stdout.lines().map(str::trim).filter(|l| !l.is_empty());

    let Some(path) = lines.next() else {
        tracing::debug!("SpotifyAB.SpotifyMusic package not found via Get-AppxPackage");
        return None;
    };

    let Some(family) = lines.next() else {
        tracing::warn!("Get-AppxPackage returned install location but no family name");
        return None;
    };

    let exe = PathBuf::from(path).join("Spotify.exe");
    if !exe.is_file() {
        tracing::warn!("Spotify.exe not found in Store install dir: {}", exe.display());
        return None;
    }

    tracing::info!("detected Spotify (Store) at {}", path);
    Some(SpotifyPackage { family_name: family.to_string(), install_location: PathBuf::from(path) })
});

enum Variant {
    Normal,
    MsStore,
}

static VARIANT: LazyLock<Variant> = LazyLock::new(|| {
    if SPOTIFY_PACKAGE.is_some() {
        tracing::info!("selected MsStore variant");
        return Variant::MsStore;
    }

    let dirs = directories::BaseDirs::new();
    if dirs.is_some_and(|d| {
        let p = d.data_dir().join("Spotify").join("Spotify.exe");
        let exists = p.is_file();
        if exists {
            tracing::info!("detected Spotify (Desktop) at {}", p.display());
        }
        exists
    }) {
        tracing::info!("selected Normal variant");
        return Variant::Normal;
    }

    tracing::warn!("could not detect Spotify installation, defaulting to Normal variant");
    Variant::Normal
});

pub(crate) fn spicetify_config_dir() -> PathBuf {
    base_dirs().data_local_dir().join("Spicetify")
}

pub(crate) const fn spotify_binary_name() -> &'static str {
    "Spotify.exe"
}

pub(crate) fn register_url_scheme() -> crate::error::Result<()> {
    use windows_registry::CURRENT_USER;

    let exe = std::env::current_exe()?;
    let root = CURRENT_USER.create(r"Software\Classes\spicetify")?;
    root.set_string("", "URL:spicetify Protocol")?;
    let command = root.create(r"shell\open\command")?;
    command.set_string("", format!("\"{}\" link \"%1\"", exe.display()))?;
    Ok(())
}

pub(crate) fn unregister_url_scheme() {
    use windows_registry::CURRENT_USER;

    if let Err(e) = CURRENT_USER.remove_tree(r"Software\Classes\spicetify") {
        tracing::debug!(error = %e, "no spicetify URL scheme to remove");
    }
}

pub(crate) fn spotify_data_dir() -> PathBuf {
    match &*VARIANT {
        Variant::Normal => base_dirs().data_dir().join("Spotify"),
        Variant::MsStore => SPOTIFY_PACKAGE
            .as_ref()
            .expect("MsStore variant set but no install dir available")
            .install_location
            .clone(),
    }
}

pub(crate) fn spotify_exec() -> PathBuf {
    match &*VARIANT {
        Variant::Normal => base_dirs().data_dir().join("Spotify").join("Spotify.exe"),
        Variant::MsStore => SPOTIFY_PACKAGE
            .as_ref()
            .expect("MsStore variant set but no package info")
            .install_location
            .join(spotify_binary_name()),
    }
}

pub(crate) fn offline_bnk_dir() -> PathBuf {
    match &*VARIANT {
        Variant::Normal => base_dirs().data_local_dir().join("Spotify"),
        Variant::MsStore => {
            let pkg = SPOTIFY_PACKAGE.as_ref().expect("MsStore variant set but no package info");
            base_dirs()
                .data_local_dir()
                .join("Packages")
                .join(&pkg.family_name)
                .join("LocalState")
                .join("Spotify")
        }
    }
}

pub(crate) fn portable_config_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let real = std::fs::canonicalize(exe).ok()?;
    let bin = real.parent()?;
    let app = bin.parent()?;
    let bin_is_bin = bin.file_name()?.eq_ignore_ascii_case("bin");
    let app_starts_with_spicetify =
        app.file_name()?.to_str().is_some_and(|s| s.starts_with("spicetify"));
    if bin_is_bin && app_starts_with_spicetify {
        let p = app.join("config");
        if p.exists() {
            return Some(p);
        }
    }
    None
}
