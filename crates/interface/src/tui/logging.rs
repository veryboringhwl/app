use std::fmt;

use anyhow::Result;
use spicetify::hooks::{HookSet, ResolvedHookSets};
use tokio::sync::mpsc::UnboundedSender;
use tracing::Level;
use tracing_subscriber::layer::Layer;
use tracing_subscriber::prelude::*;

use crate::logging::default_filter;

#[derive(Debug, Clone)]
pub(crate) struct LogLine {
    pub(crate) level: Level,
    pub(crate) message: String,
}

impl From<String> for LogLine {
    fn from(message: String) -> Self {
        Self { level: Level::INFO, message }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum TuiEvent {
    Log(LogLine),
    CommandFinished { success: bool },
    HookManifestFetched { sets: Vec<HookSet> },
    HookSetsResolved { resolved: ResolvedHookSets },
}

pub(crate) type TuiEventSender = UnboundedSender<TuiEvent>;

pub(crate) fn init_for_tui(tx: TuiEventSender) -> Result<()> {
    let layer = TuiLogLayer { tx };
    tracing_subscriber::registry()
        .with(default_filter())
        .with(layer)
        .try_init()
        .map_err(|error| anyhow::anyhow!("{error}"))?;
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
        if let Err(error) = self.tx.send(tui_event) {
            tracing::debug!(error = %error, "tui log receiver dropped");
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
