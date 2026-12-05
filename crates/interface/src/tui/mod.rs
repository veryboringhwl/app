mod command;
mod effect;
mod input;
mod log;
mod logging;
mod menu;
mod modal;
mod msg;
mod nav;
mod runtime;
mod state;
mod terminal;
mod theme;
mod view;

#[cfg(test)]
mod preview;

use anyhow::Result;
use tokio::sync::mpsc;

use crate::tui::state::AppState;
use crate::tui::terminal::TerminalGuard;

pub(crate) fn run(
    spotify_data_dir: Option<&str>,
    spotify_exec: Option<&str>,
    offline_bnk_dir: Option<&str>,
) -> Result<()> {
    let (tx, rx) = mpsc::unbounded_channel();
    logging::init_for_tui(tx.clone())?;
    let ctx = spicetify::context::build_context(spotify_data_dir, spotify_exec, offline_bnk_dir)?;
    let daemon_running = spicetify::daemon_control::is_daemon_running();
    let state = AppState::new(daemon_running);

    let mut terminal = TerminalGuard::enter()?;
    let tokio_runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let result = tokio_runtime.block_on(async {
        runtime::spawn_daemon_watcher(tx.clone(), daemon_running);
        runtime::run(terminal.terminal_mut(), state, ctx, tx, rx).await
    });
    let restore = terminal.restore();

    match (result, restore) {
        (Err(error), Err(restore_error)) => {
            tracing::error!(%restore_error, "failed to restore terminal");
            Err(error)
        }
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(()),
    }
}
