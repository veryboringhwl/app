use std::sync::Arc;
use std::time::{Duration, Instant};

use spicetify::commands::apply::{self, ApplyOutcome};
use spicetify::context::{AppContext, SharedContext};
use spicetify::spotify::xpui::SpaFingerprint;
use spicetify::spotify::{updater, xpui};
use tokio::sync::{Notify, mpsc};

const IDLE_INTERVAL: Duration = Duration::from_secs(1);
const FALLBACK_DELAY: Duration = Duration::from_millis(500);
const RETRY_DELAY: Duration = Duration::from_secs(5);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(300);

pub(crate) async fn run(
    shared: Arc<SharedContext>,
    mut wake: mpsc::UnboundedReceiver<()>,
    shutdown: Arc<Notify>,
) {
    let mut reconciler = Reconciler::default();
    let mut delay = IDLE_INTERVAL;

    loop {
        let sleep = tokio::time::sleep(delay);
        tokio::pin!(sleep);

        tokio::select! {
            () = shutdown.notified() => break,
            () = &mut sleep => {}
            Some(()) = wake.recv() => {}
        }

        let ctx = shared.load_full();
        match reconciler.reconcile(&ctx).await {
            Ok(next) => delay = next.unwrap_or(IDLE_INTERVAL),
            Err(error) => {
                tracing::warn!(%error, "auto-apply reconcile failed");
                delay = IDLE_INTERVAL;
            }
        }
    }
}

#[derive(Default)]
struct Reconciler {
    applied: Option<SpaFingerprint>,
    failure: Option<Failure>,
    seen: Option<(SpaFingerprint, Instant)>,
}

struct Failure {
    fingerprint: SpaFingerprint,
    attempts: u32,
    retry_at: Instant,
}

impl Reconciler {
    async fn reconcile(&mut self, ctx: &Arc<AppContext>) -> anyhow::Result<Option<Duration>> {
        let now = Instant::now();
        let spa_path = xpui::packed(&ctx.spotify_apps_path());
        let Some(fingerprint) = xpui::fingerprint(&spa_path)? else {
            self.applied = None;
            self.failure = None;
            self.seen = None;
            return Ok(None);
        };

        if self.applied == Some(fingerprint) {
            self.seen = None;
            return Ok(None);
        }

        if let Some(remaining) = self.failure_remaining(now, fingerprint) {
            return Ok(Some(remaining));
        }

        if updater::spotify_updater_running() {
            self.seen = None;
            let waited = tokio::task::spawn_blocking(updater::wait_for_spotify_updater).await;
            if let Err(error) = waited {
                tracing::warn!(%error, "failed to wait for the Spotify updater");
            }
            let Some(fingerprint) = xpui::fingerprint(&spa_path)? else {
                self.applied = None;
                self.failure = None;
                self.seen = None;
                return Ok(None);
            };
            if self.applied == Some(fingerprint) {
                return Ok(None);
            }
            self.apply(ctx, fingerprint).await?;
            return Ok(None);
        }

        let deadline =
            self.seen.filter(|(seen, _)| *seen == fingerprint).map(|(_, at)| at + FALLBACK_DELAY);
        match deadline {
            Some(deadline) if now < deadline => return Ok(Some(deadline - now)),
            Some(_) => {}
            None => {
                self.seen = Some((fingerprint, now));
                return Ok(Some(FALLBACK_DELAY));
            }
        }

        self.seen = None;
        self.apply(ctx, fingerprint).await?;
        Ok(None)
    }

    fn failure_remaining(&mut self, now: Instant, fingerprint: SpaFingerprint) -> Option<Duration> {
        let failure = self.failure.as_ref()?;
        if failure.fingerprint != fingerprint {
            self.failure = None;
            return None;
        }
        (now < failure.retry_at).then_some(failure.retry_at - now)
    }

    async fn apply(
        &mut self,
        ctx: &Arc<AppContext>,
        fingerprint: SpaFingerprint,
    ) -> anyhow::Result<()> {
        let apply_ctx = Arc::clone(ctx);
        let result = tokio::task::spawn_blocking(move || apply::run_with(&apply_ctx))
            .await
            .map_err(|error| anyhow::anyhow!("apply task failed: {error}"))?;

        match result {
            Ok(ApplyOutcome::Applied | ApplyOutcome::AlreadyApplied) => {
                self.applied = Some(fingerprint);
                self.failure = None;
            }
            Err(error) => self.record_failure(fingerprint, &error),
        }
        Ok(())
    }

    fn record_failure(&mut self, fingerprint: SpaFingerprint, error: &anyhow::Error) {
        let attempts = self
            .failure
            .as_ref()
            .filter(|failure| failure.fingerprint == fingerprint)
            .map_or(1, |failure| failure.attempts + 1);
        let delay = retry_delay(attempts);
        if attempts == 1 {
            tracing::warn!(%error, "auto-apply failed");
        } else {
            tracing::debug!(
                %error,
                attempts,
                delay_secs = delay.as_secs(),
                "auto-apply still failing"
            );
        }
        self.failure = Some(Failure { fingerprint, attempts, retry_at: Instant::now() + delay });
    }
}

fn retry_delay(attempts: u32) -> Duration {
    let factor = 1u32 << attempts.saturating_sub(1).min(6);
    RETRY_DELAY.saturating_mul(factor).min(MAX_RETRY_DELAY)
}
