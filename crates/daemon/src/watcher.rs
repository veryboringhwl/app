use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use notify::{Event, EventKind, RecursiveMode, Watcher};
use spicetify::context::{AppContext, SharedContext};
use spicetify::fl;
use tokio::sync::{Notify, mpsc};

const DEBOUNCE: Duration = Duration::from_millis(500);

pub fn spawn_apps_watcher(
    shared: Arc<SharedContext>,
    shutdown: Arc<Notify>,
    active: Arc<AtomicBool>,
    restart: Arc<Notify>,
) -> Option<tokio::task::JoinHandle<()>> {
    let initial_apps = (*shared.load_full()).spotify_apps_path();
    if !initial_apps.is_dir() {
        tracing::error!("{}", fl!("watch-failed", path = initial_apps.to_string_lossy()));
        return None;
    }

    active.store(true, Ordering::Release);
    Some(tokio::spawn(async move {
        loop {
            let apps = (*shared.load_full()).spotify_apps_path();
            let (wake_tx, wake_rx) = mpsc::unbounded_channel();
            let Ok(mut watcher) =
                notify::recommended_watcher(move |result: notify::Result<Event>| {
                    let Ok(event) = result else {
                        return;
                    };
                    let changed = event.paths.iter().any(|path| {
                        path.file_name().and_then(|name| name.to_str()) == Some("xpui.spa")
                    });
                    if changed && let Err(error) = wake_tx.send(()) {
                        tracing::warn!(%error, "apps watcher wake channel closed");
                    }
                })
            else {
                tracing::error!("{}", fl!("watch-failed", path = apps.to_string_lossy()));
                active.store(false, Ordering::Release);
                break;
            };
            if watcher.watch(&apps, RecursiveMode::NonRecursive).is_err() {
                tracing::error!("{}", fl!("watch-failed", path = apps.to_string_lossy()));
                active.store(false, Ordering::Release);
                break;
            }
            tracing::info!("{}", fl!("watching", path = apps.to_string_lossy()));

            let child_shutdown = Arc::new(Notify::new());
            let child_shutdown_task = Arc::clone(&child_shutdown);
            let shared_task = Arc::clone(&shared);
            let auto_apply_task = tokio::spawn(async move {
                crate::auto_apply::run(shared_task, wake_rx, child_shutdown_task).await;
            });

            tokio::select! {
                () = shutdown.notified() => {
                    child_shutdown.notify_waiters();
                    if let Err(error) = auto_apply_task.await {
                        tracing::warn!(%error, "auto-apply task failed during shutdown");
                    }
                    active.store(false, Ordering::Release);
                    break;
                }
                () = restart.notified() => {
                    child_shutdown.notify_waiters();
                    if let Err(error) = auto_apply_task.await {
                        tracing::warn!(%error, "auto-apply task failed during restart");
                    }
                    tracing::info!("restarting apps watcher for the new Spotify path");
                }
            }

            drop(watcher);
        }
    }))
}

pub fn spawn_config_watcher(
    shared: Arc<SharedContext>,
    shutdown: Arc<Notify>,
    active: Arc<AtomicBool>,
    apps_restart: Arc<Notify>,
) -> Option<tokio::task::JoinHandle<()>> {
    let config_root = shared.load().config_root.clone();
    let config_file = shared.load().config_file.clone();
    if let Err(error) = std::fs::create_dir_all(&config_root) {
        tracing::warn!(error = %error, path = %config_root.display(), "failed to create config directory");
        return None;
    }

    let (tx, rx) = mpsc::unbounded_channel();
    let Ok(mut watcher) = notify::recommended_watcher(move |res| {
        if let Err(e) = tx.send(res) {
            tracing::warn!(error = %e, "config watcher channel closed");
        }
    }) else {
        tracing::warn!("failed to create config watcher");
        return None;
    };
    if watcher.watch(&config_root, RecursiveMode::NonRecursive).is_err() {
        tracing::warn!(path = %config_root.display(), "failed to watch config directory");
        return None;
    }

    active.store(true, Ordering::Release);
    Some(tokio::spawn(async move {
        let _watcher = watcher;
        run_loop(
            rx,
            is_config_change,
            move || {
                let previous = shared.load_full().spotify_apps_path();
                match rebuild_context(&shared, &config_file) {
                    Ok(context) => {
                        let next = context.spotify_apps_path();
                        shared.store(context);
                        if next != previous {
                            apps_restart.notify_waiters();
                        }
                    }
                    Err(e) => tracing::warn!(error = %e, "failed to rebuild context"),
                }
            },
            shutdown,
        )
        .await;
        active.store(false, Ordering::Release);
    }))
}

async fn run_loop<P, A>(
    mut rx: mpsc::UnboundedReceiver<notify::Result<Event>>,
    should_trigger: P,
    mut on_trigger: A,
    shutdown: Arc<Notify>,
) where
    P: Fn(&Event) -> bool,
    A: FnMut(),
{
    let mut deadline: Option<tokio::time::Instant> = None;

    loop {
        let current = deadline;
        let sleep = async move {
            match current {
                Some(d) => tokio::time::sleep_until(d).await,
                None => std::future::pending::<()>().await,
            }
        };
        tokio::pin!(sleep);

        tokio::select! {
            biased;
            () = shutdown.notified() => break,
            () = &mut sleep => {
                deadline = None;
                on_trigger();
            }
            res = rx.recv() => {
                if res.is_none() {
                    break;
                }
                match res {
                    Some(Ok(event)) if should_trigger(&event) => {
                        deadline = Some(tokio::time::Instant::now() + DEBOUNCE);
                    }
                    Some(Err(e)) => {
                        tracing::warn!(error = %e, "file watcher error");
                    }
                    _ => {}
                }
            }
        }
    }
}

fn is_file_change(event: &Event, filename: &str) -> bool {
    event.paths.iter().any(|p| p.file_name().and_then(|s| s.to_str()) == Some(filename))
        && matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_))
}

fn is_config_change(event: &Event) -> bool {
    is_file_change(event, "config.toml")
}

fn rebuild_context(
    shared: &SharedContext,
    config_file: &std::path::Path,
) -> spicetify::error::Result<AppContext> {
    let base = shared.load_full();
    let cfg = spicetify::context::Config::load(config_file)?;
    AppContext::from_config(base.config_root.clone(), &cfg)
}
