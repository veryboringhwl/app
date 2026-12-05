use std::time::Instant;

use super::menu::MenuAction;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunStatus {
    Idle,
    Running,
    Ok,
    Error,
}

#[derive(Debug)]
pub(crate) struct CommandState {
    pub(crate) current: Option<MenuAction>,
    pub(crate) status: RunStatus,
    pub(crate) started_at: Option<Instant>,
    run_id: u64,
}

impl CommandState {
    pub(crate) fn new() -> Self {
        Self { current: None, status: RunStatus::Idle, started_at: None, run_id: 0 }
    }

    pub(crate) fn begin(&mut self, current: Option<MenuAction>) -> u64 {
        self.run_id = self.run_id.wrapping_add(1);
        self.current = current;
        self.status = RunStatus::Running;
        self.started_at = Some(Instant::now());
        self.run_id
    }

    pub(crate) fn finish(&mut self, run_id: u64, success: bool) -> bool {
        if run_id != self.run_id {
            return false;
        }
        self.status = if success { RunStatus::Ok } else { RunStatus::Error };
        self.current = None;
        self.started_at = None;
        true
    }

    pub(crate) fn is_running(&self) -> bool {
        self.status == RunStatus::Running
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_finishes_are_ignored() {
        let mut state = CommandState::new();
        let first = state.begin(None);
        let second = state.begin(None);

        assert!(!state.finish(first, true));
        assert_eq!(state.status, RunStatus::Running);

        assert!(state.finish(second, false));
        assert_eq!(state.status, RunStatus::Error);
        assert_eq!(state.current, None);
    }
}
