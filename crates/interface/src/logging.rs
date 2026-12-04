use anyhow::Result;
use tracing_subscriber::EnvFilter;

pub(crate) fn default_filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"))
}

pub(crate) fn init_for_cli() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(default_filter())
        .with_target(false)
        .without_time()
        // Diagnostics go to stderr so stdout stays pipeable.
        .with_writer(std::io::stderr)
        .try_init()
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    Ok(())
}
