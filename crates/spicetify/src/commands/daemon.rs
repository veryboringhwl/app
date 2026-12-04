use anyhow::Context;

use crate::daemon_control::{
    DaemonAutostart, bind_addr, health_check, is_daemon_running, shutdown_daemon, spawn,
};
use crate::error::Result;
use crate::fl;

#[derive(Debug, Clone, Copy)]
pub enum DaemonAction {
    Start,
    Stop,
    Install,
    Uninstall,
    Status,
}

pub(crate) fn start() -> Result<()> {
    spawn().with_context(|| fl!("failed-spawn-daemon"))?;
    tracing::info!("{}", fl!("daemon-starting"));
    Ok(())
}

#[allow(clippy::unnecessary_wraps)]
pub(crate) fn stop() -> Result<()> {
    shutdown_daemon();
    tracing::info!("{}", fl!("daemon-stopping-resp"));
    Ok(())
}

#[allow(clippy::unnecessary_wraps)]
pub(crate) fn uninstall() -> Result<()> {
    DaemonAutostart::create().uninstall();
    Ok(())
}

pub(crate) fn install() -> Result<()> {
    DaemonAutostart::create().install().map_err(Into::into)
}

#[allow(clippy::unnecessary_wraps)]
pub(crate) fn status() -> Result<()> {
    let running = is_daemon_running();
    let installed = DaemonAutostart::create().is_installed();

    if running {
        let addr = bind_addr().to_string();
        tracing::info!("{}", fl!("daemon-running", addr = addr));
        if let Some(health) = health_check() {
            tracing::info!("{}", fl!("daemon-status-version", version = health.version));
            tracing::info!(
                "{}",
                fl!("daemon-status-uptime", uptime = health.uptime_secs.to_string())
            );
            tracing::info!(
                "{}",
                fl!("daemon-status-spotify", detected = health.spotify_detected.to_string())
            );
        }
    } else {
        tracing::info!("{}", fl!("daemon-not-running-status"));
    }

    if installed {
        tracing::info!("{}", fl!("daemon-auto-start-enabled"));
    } else {
        tracing::info!("{}", fl!("daemon-auto-start-disabled"));
    }
    Ok(())
}
