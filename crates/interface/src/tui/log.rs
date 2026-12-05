use std::collections::VecDeque;

use tracing::Level;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Severity {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl From<Level> for Severity {
    fn from(level: Level) -> Self {
        match level {
            Level::ERROR => Self::Error,
            Level::WARN => Self::Warn,
            Level::INFO => Self::Info,
            Level::DEBUG => Self::Debug,
            Level::TRACE => Self::Trace,
        }
    }
}

impl Severity {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Debug => "DEBUG",
            Self::Trace => "TRACE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogKind {
    Command,
    Output,
}

#[derive(Debug, Clone)]
pub(crate) struct LogEntry {
    pub(crate) kind: LogKind,
    pub(crate) severity: Severity,
    pub(crate) message: String,
}

impl LogEntry {
    pub(crate) fn command(label: impl Into<String>) -> Self {
        Self { kind: LogKind::Command, severity: Severity::Info, message: label.into() }
    }

    pub(crate) fn output(severity: Severity, message: impl Into<String>) -> Self {
        Self { kind: LogKind::Output, severity, message: message.into() }
    }
}

impl From<String> for LogEntry {
    fn from(message: String) -> Self {
        Self::output(Severity::Info, message)
    }
}

const SCROLL_STEP: usize = 3;

#[derive(Debug)]
pub(crate) struct LogState {
    entries: VecDeque<LogEntry>,
    capacity: usize,
    scroll: usize,
}

impl LogState {
    pub(crate) fn new(capacity: usize) -> Self {
        Self { entries: VecDeque::with_capacity(capacity), capacity, scroll: 0 }
    }

    pub(crate) fn push(&mut self, entry: LogEntry) {
        if self.scroll > 0 {
            self.scroll = self.scroll.saturating_add(1);
        }
        if self.entries.len() >= self.capacity {
            let _evicted = self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.scroll = 0;
    }

    pub(crate) fn scroll_up(&mut self, visible: usize) {
        let max_scroll = self.entries.len().saturating_sub(visible);
        self.scroll = (self.scroll + SCROLL_STEP).min(max_scroll);
    }

    pub(crate) fn scroll_down(&mut self) {
        self.scroll = self.scroll.saturating_sub(SCROLL_STEP);
    }

    pub(crate) fn visible(&self, height: usize) -> Vec<&LogEntry> {
        let end = self.entries.len().saturating_sub(self.scroll);
        let start = end.saturating_sub(height);
        self.entries.iter().skip(start).take(end - start).collect()
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn scroll(&self) -> usize {
        self.scroll
    }
}
