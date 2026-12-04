use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use spicetify::context::SharedContext;
use spicetify::module::Catalog;

pub(crate) struct DaemonState {
    pub(crate) ctx: Arc<SharedContext>,
    pub(crate) shutdown: Arc<tokio::sync::Notify>,
    pub(crate) startup: std::time::Instant,
    pub(crate) apps_watcher_active: Arc<AtomicBool>,
    pub(crate) config_watcher_active: Arc<AtomicBool>,
    pub(crate) catalog: tokio::sync::RwLock<Option<Catalog>>,
    pub(crate) catalog_refresh: tokio::sync::Mutex<()>,
    spotify_version: tokio::sync::Mutex<SpotifyVersionCache>,
}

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

#[derive(Debug, Default)]
struct SpotifyVersionCache {
    fingerprint: Option<(std::time::SystemTime, u64)>,
    version: Option<semver::Version>,
}

impl DaemonState {
    pub(crate) fn new(
        ctx: Arc<SharedContext>,
        shutdown: Arc<tokio::sync::Notify>,
        apps_watcher_active: Arc<AtomicBool>,
        config_watcher_active: Arc<AtomicBool>,
    ) -> Self {
        Self {
            ctx,
            shutdown,
            startup: std::time::Instant::now(),
            apps_watcher_active,
            config_watcher_active,
            catalog: tokio::sync::RwLock::new(None),
            catalog_refresh: tokio::sync::Mutex::new(()),
            spotify_version: tokio::sync::Mutex::new(SpotifyVersionCache::default()),
        }
    }

    pub(crate) async fn ensure_catalog(&self) -> anyhow::Result<()> {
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
        let catalog = Catalog::fetch(&version, &ctx.spicetify_dir).await?;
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

        let exec = ctx.spotify_exec.clone();
        let version =
            tokio::task::spawn_blocking(move || spicetify::platform::detect_spotify_version(&exec))
                .await??;

        let mut cache = self.spotify_version.lock().await;
        cache.fingerprint = Some(fingerprint);
        cache.version = Some(version.clone());
        Ok(version)
    }
}
