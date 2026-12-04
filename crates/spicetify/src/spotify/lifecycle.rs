use std::process::{Command, Stdio};
use std::time::Duration;

use crate::context::AppContext;
use crate::error::Result;
use crate::fl;
use crate::process::{kill_image, process_running};

const START_TIMEOUT: Duration = Duration::from_secs(30);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(15);

pub fn start(ctx: &AppContext) -> Result<()> {
    if is_running(ctx) {
        tracing::info!("{}", fl!("spotify-restarted"));
        return Ok(());
    }
    spawn_detached(ctx)?;
    wait_for(ctx, true, START_TIMEOUT)?;
    tracing::info!("{}", fl!("spotify-started"));
    Ok(())
}

pub fn stop(ctx: &AppContext) -> Result<()> {
    tracing::info!("{}", fl!("spotify-stopping"));
    force_kill_spotify(ctx);
    if let Err(error) = wait_for(ctx, false, SHUTDOWN_TIMEOUT) {
        tracing::warn!("{error}");
    }
    Ok(())
}

pub fn restart(ctx: &AppContext) -> Result<()> {
    stop(ctx)?;
    start(ctx)
}

fn is_running(ctx: &AppContext) -> bool {
    let Some(image) = ctx.spotify_exec.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    process_running(image)
}

fn wait_for(ctx: &AppContext, expect_running: bool, timeout: Duration) -> Result<()> {
    let start = std::time::Instant::now();
    let mut delay = Duration::from_millis(100);
    while start.elapsed() < timeout {
        if is_running(ctx) == expect_running {
            return Ok(());
        }
        std::thread::sleep(delay);
        delay = (delay * 2).min(Duration::from_millis(800));
    }
    Err(anyhow::anyhow!(if expect_running {
        fl!("spotify-start-timeout", secs = timeout.as_secs().to_string())
    } else {
        fl!("spotify-exit-timeout")
    }))
}

fn spawn_detached(ctx: &AppContext) -> Result<()> {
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
        .map_err(|error| anyhow::anyhow!("failed to launch Spotify via open: {error}"))?;
    std::mem::forget(child);
    tracing::info!("Spotify launched via open -a /Applications/Spotify.app");
    Ok(())
}

#[cfg(windows)]
fn spawn_windows(ctx: &AppContext) -> Result<()> {
    spawn_binary(ctx)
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
            if let Err(error) = fork::setsid() {
                tracing::error!(error = %error, "setsid failed in child");
                std::process::exit(1);
            }
            let error = Command::new(exe)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .exec();
            tracing::error!(%error, "exec of Spotify failed");
            std::process::exit(1);
        }
        Err(error) => Err(anyhow::anyhow!("fork failed: {error}")),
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
        .map_err(|error| anyhow::anyhow!("process spawn failed for {}: {error}", exe.display()))?;
    std::mem::forget(child);
    tracing::info!("Spotify process spawned and detached");
    Ok(())
}

fn force_kill_spotify(ctx: &AppContext) {
    let image = ctx.spotify_exec.file_name().and_then(|name| name.to_str()).unwrap_or("Spotify");

    if !process_running(image) {
        return;
    }

    tracing::info!("force-killing Spotify processes");
    kill_image(image);
}
