use std::ffi::OsString;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::platform;

pub fn spotify_updater_running() -> bool {
    !updater_pids().is_empty() || platform::spotify_update_active()
}

fn updater_pids() -> Vec<sysinfo::Pid> {
    let Ok(mut system) = System::new() else {
        tracing::warn!("failed to initialize process list");
        return Vec::new();
    };
    let refreshed = system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing(),
    );
    tracing::trace!(refreshed, "refreshed process list");

    let candidates: Vec<sysinfo::Pid> = system
        .processes()
        .values()
        .filter(|process| plausible_updater_name(process.name()))
        .map(sysinfo::Process::pid)
        .collect();

    if candidates.is_empty() {
        return Vec::new();
    }

    let refreshed = system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&candidates),
        false,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    tracing::trace!(refreshed, "refreshed updater command lines");

    candidates
        .into_iter()
        .filter(|pid| system.process(*pid).is_some_and(is_spotify_updater))
        .collect()
}

fn plausible_updater_name(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy().to_ascii_lowercase();
    name.starts_with("sp_relauncher")
        || name.contains("spotify")
        || name.contains("setup")
        || name.contains("install")
        || name.contains("launcher")
}

fn is_spotify_updater(process: &sysinfo::Process) -> bool {
    #[cfg(target_os = "macos")]
    if process.name().to_string_lossy().to_ascii_lowercase().starts_with("sp_relauncher") {
        return true;
    }

    let Some(exe) = process.exe() else {
        return false;
    };
    let Some(identity) = platform::binary_identity(exe) else {
        return false;
    };
    is_installer_identity(&identity, process.cmd())
}

fn is_installer_identity(identity: &platform::BinaryIdentity, args: &[OsString]) -> bool {
    let original = identity.original_filename.as_deref().unwrap_or_default();
    let description = identity
        .file_description
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .replace(' ', "");
    let product = identity.product_name.as_deref().unwrap_or_default();
    let has =
        |arg: &str| args.iter().any(|value| value.to_string_lossy().eq_ignore_ascii_case(arg));
    let update_task = has("--update-task");
    let update_complete = has("/UPDATECOMPLETE") || has("/INSTALLCOMPLETE");

    original.eq_ignore_ascii_case("installer_stub.exe")
        || original.eq_ignore_ascii_case("SpotifyInstaller.exe")
        || description.contains("spotifyinstaller")
        || (original.eq_ignore_ascii_case("SpotifyLauncher.exe") && update_task)
        || (product.eq_ignore_ascii_case("Spotify") && (update_task || update_complete))
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn wait_for_spotify_updater() {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    loop {
        let pids = updater_pids();
        if pids.is_empty() {
            if platform::spotify_update_active() {
                std::thread::sleep(std::time::Duration::from_millis(100));
                continue;
            }
            return;
        }

        let mut opened = false;
        for pid in pids {
            let Ok(handle) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid.as_u32()) })
            else {
                continue;
            };
            opened = true;
            let event = unsafe { WaitForSingleObject(handle, INFINITE) };
            tracing::trace!(?event, "Spotify updater exited");
            if let Err(error) = unsafe { CloseHandle(handle) } {
                tracing::debug!(%error, "failed to close updater process handle");
            }
        }

        if !opened {
            while platform::spotify_update_active() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            return;
        }
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn wait_for_spotify_updater() {
    loop {
        let pids = updater_pids();
        if pids.is_empty() {
            return;
        }

        let kqueue = unsafe { libc::kqueue() };
        if kqueue < 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            continue;
        }

        let changes: Vec<libc::kevent> = pids
            .iter()
            .map(|pid| libc::kevent {
                ident: pid.as_u32() as usize,
                filter: libc::EVFILT_PROC,
                flags: libc::EV_ADD | libc::EV_ONESHOT,
                fflags: libc::NOTE_EXIT,
                data: 0,
                udata: std::ptr::null_mut(),
            })
            .collect();
        let Ok(change_count) = libc::c_int::try_from(changes.len()) else {
            if unsafe { libc::close(kqueue) } != 0 {
                tracing::debug!("failed to close kqueue handle");
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            continue;
        };

        let mut event: libc::kevent = unsafe { std::mem::zeroed() };
        let count = unsafe {
            libc::kevent(
                kqueue,
                changes.as_ptr(),
                change_count,
                std::ptr::from_mut(&mut event),
                1,
                std::ptr::null(),
            )
        };
        if unsafe { libc::close(kqueue) } != 0 {
            tracing::debug!("failed to close kqueue handle");
        }

        if count <= 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

#[cfg(target_os = "linux")]
pub fn wait_for_spotify_updater() {}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn wait_for_spotify_updater() {
    while spotify_updater_running() {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
