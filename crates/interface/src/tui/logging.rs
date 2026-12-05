use std::fmt;

use anyhow::Result;
use tokio::sync::mpsc::UnboundedSender;
use tracing_subscriber::layer::Layer;
use tracing_subscriber::prelude::*;

use crate::logging::default_filter;
use crate::tui::log::{LogEntry, Severity};
use crate::tui::msg::Msg;

pub(crate) fn init_for_tui(tx: UnboundedSender<Msg>) -> Result<()> {
    let layer = TuiLogLayer { tx };
    tracing_subscriber::registry()
        .with(default_filter())
        .with(layer)
        .try_init()
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    Ok(())
}

struct TuiLogLayer {
    tx: UnboundedSender<Msg>,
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
        let entry =
            LogEntry::output(Severity::from(*event.metadata().level()), visitor.into_message());
        if let Err(error) = self.tx.send(Msg::Log(entry)) {
            tracing::debug!(error = %error, "tui log receiver dropped");
        }
    }
}

#[derive(Default)]
struct MessageVisitor {
    message: Option<String>,
    fields: Vec<String>,
}

impl MessageVisitor {
    fn into_message(self) -> String {
        let mut line = self.message.unwrap_or_default();
        if !self.fields.is_empty() {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&self.fields.join(" "));
        }
        line
    }

    fn record(&mut self, field: &tracing::field::Field, value: String) {
        if field.name() == "message" {
            self.message = Some(value);
        } else {
            self.fields.push(format!("{}={}", field.name(), value));
        }
    }
}

impl tracing::field::Visit for MessageVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
        self.record(field, format!("{value:?}"));
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.record(field, value.to_string());
    }

    fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
        self.record(field, value.to_string());
    }

    fn record_i64(&mut self, field: &tracing::field::Field, value: i64) {
        self.record(field, value.to_string());
    }

    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        self.record(field, value.to_string());
    }

    fn record_f64(&mut self, field: &tracing::field::Field, value: f64) {
        self.record(field, value.to_string());
    }
}
