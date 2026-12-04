use std::fmt;
use std::sync::OnceLock;

use anyhow::Result;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tracing::Level;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::Layer;
use tracing_subscriber::prelude::*;

use crate::hooks::{HookSet, ResolvedHookSets};

#[derive(Debug, Clone)]
pub struct LogLine {
    pub level: Level,
    pub message: String,
}

impl From<String> for LogLine {
    fn from(message: String) -> Self {
        Self { level: Level::INFO, message }
    }
}

#[derive(Debug, Clone)]
pub enum TuiEvent {
    Log(LogLine),
    CommandFinished { success: bool },
    HookManifestFetched { sets: Vec<HookSet> },
    HookSetsResolved { resolved: ResolvedHookSets },
}

pub type TuiEventSender = UnboundedSender<TuiEvent>;

pub type TuiEventReceiver = UnboundedReceiver<TuiEvent>;

fn default_filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"))
}

pub fn init_for_tui(tx: TuiEventSender) -> Result<()> {
    let layer = TuiLogLayer { tx };
    tracing_subscriber::registry()
        .with(default_filter())
        .with(layer)
        .try_init()
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(())
}

pub fn init_for_file(path: &std::path::Path) -> Result<()> {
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
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(())
}
pub fn init_for_cli() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(default_filter())
        .with_target(false)
        .without_time()
        .try_init()
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(())
}

struct TuiLogLayer {
    tx: TuiEventSender,
}

impl<S> Layer<S> for TuiLogLayer
where
    S: tracing::Subscriber,
{
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let mut visitor = MessageVisitor::default();
        event.record(&mut visitor);
        let message = visitor.into_message();
        let tui_event = TuiEvent::Log(LogLine { level: *event.metadata().level(), message });
        if let Err(e) = self.tx.send(tui_event) {
            tracing::debug!(error = %e, "tui log receiver dropped");
        }
    }
}

#[derive(Default)]
struct MessageVisitor {
    message: Option<String>,
}

impl MessageVisitor {
    fn into_message(self) -> String {
        self.message.unwrap_or_default()
    }
}

impl tracing::field::Visit for MessageVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            self.message = Some(format!("{value:?}"));
        }
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "message" {
            self.message = Some(value.to_string());
        }
    }
}
