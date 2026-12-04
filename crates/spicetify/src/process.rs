use std::ffi::{OsStr, OsString};
use std::process::{Command, Stdio};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::context::AppContext;
use crate::error::Result;

pub(crate) fn process_running(name: &str) -> bool {
    let Ok(mut system) = System::new() else {
        tracing::warn!("failed to initialize process list");
        return false;
    };
    let refreshed = system.refresh_processes(ProcessesToUpdate::All, true);
    tracing::trace!(refreshed, "refreshed process list");
    system.processes().values().any(|process| process_name_matches(process.name(), name))
}

pub fn spotify_updater_running() -> bool {
    !updater_pids().is_empty() || crate::platform::spotify_update_active()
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

fn plausible_updater_name(name: &OsStr) -> bool {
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
    let Some(identity) = crate::platform::binary_identity(exe) else {
        return false;
    };
    is_installer_identity(&identity, process.cmd())
}

fn is_installer_identity(identity: &crate::platform::BinaryIdentity, args: &[OsString]) -> bool {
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
            if crate::platform::spotify_update_active() {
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
            while crate::platform::spotify_update_active() {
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
        let mut event: libc::kevent = unsafe { std::mem::zeroed() };
        let count = unsafe {
            libc::kevent(
                kqueue,
                changes.as_ptr(),
                changes.len() as libc::c_int,
                std::ptr::from_mut(&mut event),
                1,
                std::ptr::null(),
            )
        };
        unsafe { libc::close(kqueue) };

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

pub(crate) fn kill_image(name: &str) {
    let Ok(mut system) = System::new() else {
        tracing::warn!("failed to initialize process list");
        return;
    };
    let refreshed = system.refresh_processes(ProcessesToUpdate::All, true);
    tracing::trace!(refreshed, "refreshed process list");

    let mut found = false;
    for process in system.processes().values() {
        if !process_name_matches(process.name(), name) {
            continue;
        }
        found = true;
        if !process.kill() {
            tracing::warn!(%name, pid = process.pid().as_u32(), "failed to kill process");
        }
    }

    if !found {
        tracing::debug!(%name, "no matching process to kill");
    }
}

fn process_name_matches(actual: &OsStr, expected: &str) -> bool {
    let actual = actual.to_string_lossy();
    let actual = actual.strip_suffix(".exe").unwrap_or(&actual);
    let expected = expected.strip_suffix(".exe").unwrap_or(expected);
    actual.eq_ignore_ascii_case(expected)
}

pub fn spawn_detached(ctx: &AppContext) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        spawn_macos(ctx)
    }
    #[cfg(windows)]
    {
        spawn_windows(ctx)
    }
    #[cfg(target_os = "linux")]
    {
        spawn_linux(ctx)
    }
}

#[cfg(target_os = "macos")]
fn spawn_macos(_ctx: &AppContext) -> Result<()> {
    let child = Command::new("open")
        .args(["-a", "/Applications/Spotify.app", "--args"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("failed to launch Spotify via open: {e}"))?;
    std::mem::forget(child);
    tracing::info!("Spotify launched via open -a /Applications/Spotify.app");
    Ok(())
}

#[cfg(windows)]
fn spawn_windows(ctx: &AppContext) -> Result<()> {
    use std::os::windows::process::CommandExt;

    use windows::Win32::System::Threading::{
        CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS,
    };

    if !ctx.mirror {
        return spawn_binary(ctx);
    }

    let exe = &ctx.spotify_exec;
    if !exe.is_file() {
        return Err(anyhow::anyhow!("Spotify executable not found at {}", exe.display()));
    }

    let dest_apps = ctx.dest_apps_path();
    let child = Command::new(exe)
        .arg(format!("--app-directory={}", dest_apps.display()))
        .creation_flags((CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS).0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("failed to launch AppX Spotify: {e}"))?;
    std::mem::forget(child);
    tracing::info!(path = %exe.display(), "Spotify (AppX) launched");
    Ok(())
}

#[cfg(target_os = "linux")]
fn spawn_linux(ctx: &AppContext) -> Result<()> {
    use std::os::unix::process::CommandExt;

    let exe = &ctx.spotify_exec;
    if !exe.is_file() {
        return Err(anyhow::anyhow!("Spotify executable not found at {}", exe.display()));
    }

    match fork::fork() {
        Ok(fork::Fork::Parent(pid)) => {
            tracing::info!(pid, "Spotify process spawned and detached");
            Ok(())
        }
        Ok(fork::Fork::Child) => {
            if let Err(e) = fork::setsid() {
                tracing::error!(error = %e, "setsid failed in child");
                std::process::exit(1);
            }
            let err = Command::new(exe)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .exec();
            tracing::error!(%err, "exec of Spotify failed");
            std::process::exit(1);
        }
        Err(e) => Err(anyhow::anyhow!("fork failed: {e}")),
    }
}

#[cfg(windows)]
fn spawn_binary(ctx: &AppContext) -> Result<()> {
    use std::os::windows::process::CommandExt;

    use windows::Win32::System::Threading::{
        CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS,
    };

    let exe = &ctx.spotify_exec;
    if !exe.is_file() {
        return Err(anyhow::anyhow!("Spotify executable not found at {}", exe.display()));
    }

    let child = Command::new(exe)
        .creation_flags((CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS).0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("process spawn failed for {}: {e}", exe.display()))?;
    std::mem::forget(child);
    tracing::info!("Spotify process spawned and detached");
    Ok(())
}

pub fn force_kill_spotify(ctx: &AppContext) {
    let image = ctx.spotify_exec.file_name().and_then(|s| s.to_str()).unwrap_or("Spotify");

    if !process_running(image) {
        return;
    }

    tracing::info!("force-killing Spotify processes");
    kill_image(image);
}
