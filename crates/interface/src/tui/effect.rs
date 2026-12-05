use spicetify::commands::Command;
use spicetify::hooks::HookSet;

#[derive(Debug)]
pub(crate) enum Effect {
    RunCommand { run_id: u64, command: Command },
    FetchHookManifest { fetch_id: u64 },
    ResolveHookSets { fetch_id: u64, sets: Vec<HookSet> },
}
