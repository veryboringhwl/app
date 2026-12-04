use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use spicetify::Catalog;
use spicetify::context::{AppContext, SharedContext};
use spicetify::daemon::bind_addr;

use crate::{routes, watcher};

const INSTANCE_LOCK_PATH: &str = "spicetify-daemon.lock";

const SHUTDOWN_GRACE: Duration = Duration::from_secs(1);

impl std::fmt::Debug for DaemonState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DaemonState")
            .field("ctx", &self.ctx)
            .field("shutdown", &self.shutdown)
            .field("startup", &self.startup)
            .field("apps_watcher_active", &self.apps_watcher_active)
            .field("config_watcher_active", &self.config_watcher_active)
            .field("catalog", &self.catalog)
            .field("catalog_refresh", &self.catalog_refresh)
            .field("spotify_version", &self.spotify_version)
            .finish()
    }
}

pub struct DaemonState {
    pub ctx: Arc<SharedContext>,
    pub shutdown: Arc<tokio::sync::Notify>,
    pub startup: std::time::Instant,
    pub apps_watcher_active: Arc<AtomicBool>,
    pub config_watcher_active: Arc<AtomicBool>,
    pub catalog: tokio::sync::RwLock<Option<Catalog>>,
    pub catalog_refresh: tokio::sync::Mutex<()>,
    spotify_version: tokio::sync::Mutex<SpotifyVersionCache>,
}

#[derive(Debug, Default)]
struct SpotifyVersionCache {
    fingerprint: Option<(std::time::SystemTime, u64)>,
    version: Option<semver::Version>,
}

impl DaemonState {
    pub async fn ensure_catalog(&self) -> anyhow::Result<()> {
        let _refresh = self.catalog_refresh.lock().await;
        let stale = {
            let catalog = self.catalog.read().await;
            catalog.as_ref().is_none_or(Catalog::is_stale)
        };
        if !stale {
            return Ok(());
        }

        let version = self.spotify_version().await?;
        let ctx = self.ctx.load_full();
        let catalog = Catalog::fetch(&version, &ctx.config_root).await?;
        *self.catalog.write().await = Some(catalog);
        Ok(())
    }

    async fn spotify_version(&self) -> anyhow::Result<semver::Version> {
        let ctx = self.ctx.load_full();
        let metadata = std::fs::metadata(&ctx.spotify_exec)?;
        let fingerprint = (metadata.modified()?, metadata.len());

        {
            let cache = self.spotify_version.lock().await;
            if cache.fingerprint == Some(fingerprint)
                && let Some(version) = &cache.version
            {
                return Ok(version.clone());
            }
        }

        let version = tokio::task::spawn_blocking(move || {
            spicetify::hooks::version_detect::detect_spotify_version(&ctx)
        })
        .await??;

        let mut cache = self.spotify_version.lock().await;
        cache.fingerprint = Some(fingerprint);
        cache.version = Some(version.clone());
        Ok(version)
    }
}

pub fn run() -> anyhow::Result<()> {
    let config_root = spicetify::platform::default_spicetify_config_dir();
    let config_file = config_root.join("config.toml");
    let cfg = spicetify::context::Config::load(&config_file)?;
    let ctx = AppContext::from_config(config_root, &cfg)?;

    start(ctx)
}

fn start(ctx: AppContext) -> anyhow::Result<()> {
    let _lock = acquire_instance_lock(&ctx.config_root)?;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()?;
    runtime.block_on(async move {
        let shared = Arc::new(SharedContext::new(ctx));
        let shutdown = Arc::new(tokio::sync::Notify::new());
        let apps_watcher_active = Arc::new(AtomicBool::new(false));
        let config_watcher_active = Arc::new(AtomicBool::new(false));
        let state = Arc::new(DaemonState {
            ctx: Arc::clone(&shared),
            shutdown: Arc::clone(&shutdown),
            startup: std::time::Instant::now(),
            apps_watcher_active: Arc::clone(&apps_watcher_active),
            config_watcher_active: Arc::clone(&config_watcher_active),
            catalog: tokio::sync::RwLock::new(None),
            catalog_refresh: tokio::sync::Mutex::new(()),
            spotify_version: tokio::sync::Mutex::new(SpotifyVersionCache::default()),
        });

        let _startup_catalog = tokio::spawn({
            let state = Arc::clone(&state);
            async move {
                if let Err(error) = state.ensure_catalog().await {
                    tracing::warn!(
                        error = %format!("{error:#}"),
                        "failed to load module catalog at startup"
                    );
                    return;
                }

                let catalog = state.catalog.read().await;
                let Some(catalog) = catalog.as_ref() else {
                    return;
                };
                let ctx = state.ctx.load_full();
                if let Err(error) = catalog.enforce_blacklist(&ctx.config_root) {
                    tracing::warn!(error = %error, "failed to enforce module blacklist");
                }
            }
        });

        let revocation_state = Arc::clone(&state);
        let revocation_shutdown = Arc::clone(&shutdown);
        let _revocation = tokio::spawn(async move {
            let mut ticker = tokio::time::interval_at(
                tokio::time::Instant::now() + spicetify::CATALOG_TTL,
                spicetify::CATALOG_TTL,
            );
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut refresh_failing = false;
            loop {
                tokio::select! {
                    () = revocation_shutdown.notified() => break,
                    _ = ticker.tick() => {
                        if let Err(error) = revocation_state.ensure_catalog().await {
                            if refresh_failing {
                                tracing::debug!(
                                    error = %format!("{error:#}"),
                                    "catalog refresh still failing"
                                );
                            } else {
                                tracing::warn!(
                                    error = %format!("{error:#}"),
                                    "failed to refresh catalog for revocation"
                                );
                                refresh_failing = true;
                            }
                            continue;
                        }
                        refresh_failing = false;
                        let catalog = revocation_state.catalog.read().await;
                        let Some(catalog) = catalog.as_ref() else {
                            continue;
                        };
                        let ctx = revocation_state.ctx.load_full();
                        if let Err(error) = catalog.enforce_blacklist(&ctx.config_root) {
                            tracing::warn!(error = %error, "failed to enforce module blacklist");
                        }
                    }
                }
            }
        });

        let apps_restart = Arc::new(tokio::sync::Notify::new());
        let apps = watcher::spawn_apps_watcher(
            Arc::clone(&shared),
            Arc::clone(&shutdown),
            Arc::clone(&apps_watcher_active),
            Arc::clone(&apps_restart),
        );
        let cfg = watcher::spawn_config_watcher(
            Arc::clone(&shared),
            Arc::clone(&shutdown),
            Arc::clone(&config_watcher_active),
            apps_restart,
        );

        run_server(state, shutdown, apps, cfg).await
    })
}

async fn run_server(
    state: Arc<DaemonState>,
    shutdown: Arc<tokio::sync::Notify>,
    apps: Option<tokio::task::JoinHandle<()>>,
    cfg: Option<tokio::task::JoinHandle<()>>,
) -> anyhow::Result<()> {
    let app = routes::build(state);
    let listener = tokio::net::TcpListener::bind(bind_addr()).await?;
    tracing::info!("{}", spicetify::fl!("daemon-listening", addr = bind_addr().to_string()));

    let ctrl_c_notify = Arc::clone(&shutdown);
    let ctrl_c_hdl = tokio::spawn(async move {
        if let Err(e) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %e, "failed to install Ctrl-C handler");
            return;
        }
        tracing::info!("received Ctrl-C, shutting down");
        ctrl_c_notify.notify_waiters();
    });

    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown.notified().await;
        })
        .await?;

    ctrl_c_hdl.abort();

    let timed_out = tokio::time::timeout(SHUTDOWN_GRACE, async {
        if let Some(h) = apps
            && h.await.is_err()
        {
            tracing::warn!("apps watcher task failed to complete");
        }
        if let Some(h) = cfg
            && h.await.is_err()
        {
            tracing::warn!("config watcher task failed to complete");
        }
    })
    .await
    .is_err();

    if timed_out {
        tracing::warn!("shutdown grace period elapsed, forcing exit");
    }

    Ok(())
}

fn acquire_instance_lock(config_root: &Path) -> anyhow::Result<LockGuard> {
    std::fs::create_dir_all(config_root)?;
    let lock_path = config_root.join(INSTANCE_LOCK_PATH);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
        .map_err(|e| anyhow::anyhow!("failed to open lock file: {e}"))?;
    fs4::FileExt::try_lock(&file)
        .map_err(|_| anyhow::anyhow!("another daemon is already running"))?;
    Ok(LockGuard { _file: file })
}

#[derive(Debug)]
pub struct LockGuard {
    _file: std::fs::File,
}
