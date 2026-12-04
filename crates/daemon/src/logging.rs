use std::sync::OnceLock;

use anyhow::Result;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

fn default_filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"))
}

pub(crate) fn init_for_file(path: &std::path::Path) -> Result<()> {
    static LOG_GUARD: OnceLock<WorkerGuard> = OnceLock::new();

    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("log path {} has no parent", path.display()))?;
    std::fs::create_dir_all(parent)?;

    let appender = tracing_appender::rolling::daily(parent, "daemon.log");
    let (writer, guard) = tracing_appender::non_blocking(appender);
    drop(LOG_GUARD.set(guard));

    tracing_subscriber::fmt()
        .with_env_filter(default_filter())
        .with_target(true)
        .with_ansi(false)
        .with_writer(writer)
        .try_init()
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    Ok(())
}
