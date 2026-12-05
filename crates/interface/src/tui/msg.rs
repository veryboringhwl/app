use crossterm::event::{KeyEvent, MouseEvent};
use spicetify::hooks::{HookSet, ResolvedHookSets};

use super::log::LogEntry;

#[derive(Debug)]
pub(crate) enum Msg {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize,
    Tick,
    Log(LogEntry),
    CommandFinished { run_id: u64, success: bool },
    HookManifestFetched { fetch_id: u64, sets: Vec<HookSet> },
    HookSetsResolved { fetch_id: u64, resolved: ResolvedHookSets },
    DaemonChanged(bool),
}
