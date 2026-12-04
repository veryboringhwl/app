use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

mod autostart;
mod process;

pub use autostart::{DaemonAutostart, DaemonAutostartError};
pub(crate) use process::spawn;

pub const CLIENT_HEADER: &str = "x-spicetify-client";

const BIND_ADDR: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST), 7967);

#[must_use]
pub fn bind_addr() -> SocketAddr {
    BIND_ADDR
}

#[must_use]
pub(crate) fn daemon_binary_name() -> &'static str {
    if cfg!(windows) { "spicetify-daemon.exe" } else { "spicetify-daemon" }
}

#[must_use]
pub(crate) fn daemon_binary_for(exe: &Path) -> PathBuf {
    let dir = exe.parent().expect("current_exe always has a parent directory");
    dir.join(daemon_binary_name())
}

pub(crate) fn daemon_binary_path() -> std::io::Result<PathBuf> {
    Ok(daemon_binary_for(&std::env::current_exe()?))
}

#[must_use]
pub fn is_daemon_running() -> bool {
    std::net::TcpStream::connect_timeout(&BIND_ADDR, Duration::from_millis(250)).is_ok()
}

#[must_use]
pub fn health_check() -> Option<HealthInfo> {
    let client = crate::http::daemon_local_client();
    let response = client.get(format!("http://{BIND_ADDR}/health")).send().ok()?;
    response.json().ok()
}

const SHUTDOWN_WAIT: Duration = Duration::from_secs(3);
const SHUTDOWN_POLL: Duration = Duration::from_millis(50);

pub fn shutdown_daemon() {
    tracing::info!("Shutting down daemon");
    let client = crate::http::daemon_local_client();
    let request = client.post(format!("http://{BIND_ADDR}/shutdown")).header(CLIENT_HEADER, "cli");
    if let Err(error) = request.send() {
        tracing::warn!(error = %error, "failed to send shutdown request to daemon");
    }

    if wait_for_daemon_exit(SHUTDOWN_WAIT) {
        tracing::info!("daemon stopped");
        return;
    }

    tracing::warn!("daemon did not stop within {}s; forcing", SHUTDOWN_WAIT.as_secs());
    force_kill_daemon();
}

fn wait_for_daemon_exit(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while is_daemon_running() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(SHUTDOWN_POLL);
    }
    true
}

fn force_kill_daemon() {
    let name = daemon_binary_name();
    tracing::info!("ensuring daemon is stopped");
    crate::process::kill_image(name);
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthInfo {
    pub version: String,
    pub uptime_secs: u64,
    pub apps_watcher_active: bool,
    pub config_watcher_active: bool,
    pub spotify_detected: bool,
}
