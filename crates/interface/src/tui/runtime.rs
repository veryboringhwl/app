use std::panic;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::event::Event;
use ratatui::layout::Rect;
use spicetify::commands::Command;
use spicetify::context::AppContext;
use spicetify::fl;
use spicetify::hooks;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio_stream::StreamExt;

use crate::tui::effect::Effect;
use crate::tui::log::{LogEntry, Severity};
use crate::tui::msg::Msg;
use crate::tui::state::AppState;
use crate::tui::terminal::TuiTerminal;
use crate::tui::view;

const TICK: Duration = Duration::from_millis(80);
const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(8);
const DAEMON_POLL: Duration = Duration::from_secs(2);

pub(crate) async fn run(
    terminal: &mut TuiTerminal,
    mut state: AppState,
    ctx: AppContext,
    tx: UnboundedSender<Msg>,
    mut rx: UnboundedReceiver<Msg>,
) -> Result<()> {
    let mut events = crossterm::event::EventStream::new();
    let mut area = terminal_area(terminal)?;
    let mut next_tick = Instant::now() + TICK;
    let mut next_frame = Instant::now();
    let mut dirty = true;

    loop {
        if state.should_quit {
            return Ok(());
        }

        let now = Instant::now();
        if dirty && now >= next_frame {
            terminal.draw(|frame| view::draw(frame, &state)).map(|_| ())?;
            dirty = false;
            next_frame = now + MIN_FRAME_INTERVAL;
        }

        let frame_deadline = dirty.then_some(next_frame);
        let frame_wake = async move {
            match frame_deadline {
                Some(deadline) => tokio::time::sleep_until(deadline.into()).await,
                None => std::future::pending::<()>().await,
            }
        };
        tokio::pin!(frame_wake);

        let running = state.command.is_running();
        let tick = async move {
            if running {
                tokio::time::sleep_until(next_tick.into()).await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        tokio::pin!(tick);

        let mut effects = Vec::new();
        tokio::select! {
            event = events.next() => {
                match event {
                    Some(Ok(Event::Key(key))) => effects.extend(state.update(Msg::Key(key), area)),
                    Some(Ok(Event::Mouse(mouse))) => effects.extend(state.update(Msg::Mouse(mouse), area)),
                    Some(Ok(Event::Resize(_, _))) => {
                        area = terminal_area(terminal)?;
                        effects.extend(state.update(Msg::Resize, area));
                    }
                    Some(Ok(_)) => {}
                    Some(Err(error)) => return Err(error.into()),
                    None => return Ok(()),
                }
            }
            message = rx.recv() => {
                let Some(message) = message else {
                    return Ok(());
                };
                effects.extend(state.update(message, area));
                while let Ok(message) = rx.try_recv() {
                    effects.extend(state.update(message, area));
                }
            }
            () = &mut tick => {
                next_tick = Instant::now() + TICK;
                effects.extend(state.update(Msg::Tick, area));
            }
            () = &mut frame_wake => {}
        }

        dirty = true;
        for effect in effects {
            execute(effect, &ctx, &tx);
        }
    }
}

fn terminal_area(terminal: &TuiTerminal) -> Result<Rect> {
    let size = terminal.size()?;
    Ok(Rect::new(0, 0, size.width, size.height))
}

fn execute(effect: Effect, ctx: &AppContext, tx: &UnboundedSender<Msg>) {
    match effect {
        Effect::RunCommand { run_id, command } => {
            spawn_command(run_id, command, ctx.clone(), tx.clone());
        }
        Effect::FetchHookManifest { fetch_id } => spawn_manifest_fetch(fetch_id, tx.clone()),
        Effect::ResolveHookSets { fetch_id, sets } => {
            spawn_hook_resolution(fetch_id, sets, ctx.clone(), tx.clone());
        }
    }
}

fn spawn_command(run_id: u64, command: Command, ctx: AppContext, tx: UnboundedSender<Msg>) {
    drop(tokio::task::spawn_blocking(move || {
        let result = panic::catch_unwind(panic::AssertUnwindSafe(|| {
            spicetify::commands::dispatch(&command, &ctx)
        }));
        let (success, failure) = match result {
            Ok(Ok(())) => (true, None),
            Ok(Err(error)) => (false, Some(format!("{error}"))),
            Err(panic) => {
                let message = if let Some(text) = panic.downcast_ref::<&str>() {
                    (*text).to_string()
                } else if let Some(text) = panic.downcast_ref::<String>() {
                    text.clone()
                } else {
                    "command panicked".to_string()
                };
                (false, Some(format!("PANIC {message}")))
            }
        };

        if let Some(message) = failure {
            let entry = LogEntry::output(Severity::Error, message);
            if tx.send(Msg::Log(entry)).is_err() {
                return;
            }
        }
        let _sent = tx.send(Msg::CommandFinished { run_id, success });
    }));
}

fn spawn_manifest_fetch(fetch_id: u64, tx: UnboundedSender<Msg>) {
    drop(tokio::spawn(async move {
        match hooks::manifest::fetch_hook_sets_async().await {
            Ok(sets) => {
                let _sent = tx.send(Msg::HookManifestFetched { fetch_id, sets });
            }
            Err(error) => {
                let entry = LogEntry::output(
                    Severity::Error,
                    fl!("tui-hook-fetch-failed", error = error.to_string()),
                );
                let _sent = tx.send(Msg::Log(entry));
            }
        }
    }));
}

fn spawn_hook_resolution(
    fetch_id: u64,
    sets: Vec<hooks::HookSet>,
    ctx: AppContext,
    tx: UnboundedSender<Msg>,
) {
    drop(tokio::task::spawn_blocking(move || {
        let resolved = hooks::resolve_hook_sets(&sets, &ctx);
        let _sent = tx.send(Msg::HookSetsResolved { fetch_id, resolved });
    }));
}

pub(crate) fn spawn_daemon_watcher(tx: UnboundedSender<Msg>, initial: bool) {
    drop(tokio::spawn(async move {
        let mut running = initial;
        loop {
            tokio::time::sleep(DAEMON_POLL).await;
            match tokio::task::spawn_blocking(spicetify::daemon_control::is_daemon_running).await {
                Ok(next) if next != running => {
                    running = next;
                    if tx.send(Msg::DaemonChanged(next)).is_err() {
                        break;
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(%error, "daemon watcher task failed");
                }
            }
        }
    }));
}
