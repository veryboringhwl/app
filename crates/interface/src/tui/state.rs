use ratatui::layout::Rect;
use spicetify::commands::{ChecksumSource, Command, SyncTarget};
use spicetify::fl;
use spicetify::hooks::ResolvedHookSets;

use crate::tui::command::{CommandState, RunStatus};
use crate::tui::effect::Effect;
use crate::tui::log::{LogEntry, LogState, Severity};
use crate::tui::menu::{Activation, MenuAction, MenuState};
use crate::tui::modal::{HookSelector, InputFlow, Modal, QuitDialog};
use crate::tui::msg::Msg;
use crate::tui::theme::{SPINNER_FRAMES, Theme};
use crate::tui::view::layout::{self, ViewLayout};

const LOG_CAPACITY: usize = 400;

#[derive(Debug)]
pub(crate) struct AppState {
    pub(crate) theme: Theme,
    pub(crate) menu: MenuState,
    pub(crate) modal: Modal,
    pub(crate) command: CommandState,
    pub(crate) log: LogState,
    pub(crate) spinner_frame: usize,
    pub(crate) daemon_running: bool,
    pub(crate) mouse_pos: (u16, u16),
    pub(crate) pointer_active: bool,
    pub(crate) should_quit: bool,
    fetch_id: u64,
}

impl AppState {
    pub(crate) fn new(daemon_running: bool) -> Self {
        Self {
            theme: Theme::default(),
            menu: MenuState::new(),
            modal: Modal::None,
            command: CommandState::new(),
            log: LogState::new(LOG_CAPACITY),
            spinner_frame: 0,
            daemon_running,
            mouse_pos: (0, 0),
            pointer_active: false,
            should_quit: false,
            fetch_id: 0,
        }
    }

    pub(crate) fn view_layout(&self, viewport: Rect) -> ViewLayout {
        let menu_rows = u16::try_from(self.menu.item_count()).unwrap_or(u16::MAX);
        let menu_label_width = u16::try_from(self.menu.max_label_width()).unwrap_or(u16::MAX);
        layout::compute(viewport, menu_rows, menu_label_width, self.modal.kind())
    }

    pub(crate) fn update(&mut self, msg: Msg, viewport: Rect) -> Vec<Effect> {
        match msg {
            Msg::Key(key) => self.handle_key(key, viewport),
            Msg::Mouse(mouse) => self.handle_mouse(mouse, viewport),
            Msg::Resize => Vec::new(),
            Msg::Tick => {
                self.spinner_frame = (self.spinner_frame + 1) % SPINNER_FRAMES.len();
                Vec::new()
            }
            Msg::Log(entry) => {
                self.log.push(entry);
                Vec::new()
            }
            Msg::CommandFinished { run_id, success } => {
                let _applied = self.command.finish(run_id, success);
                Vec::new()
            }
            Msg::HookManifestFetched { fetch_id, sets } => self.on_hook_manifest(fetch_id, sets),
            Msg::HookSetsResolved { fetch_id, resolved } => self.on_hook_sets(fetch_id, resolved),
            Msg::DaemonChanged(running) => {
                self.daemon_running = running;
                Vec::new()
            }
        }
    }

    pub(crate) fn activate_selected(&mut self) -> Vec<Effect> {
        if self.command.status == RunStatus::Running {
            return Vec::new();
        }
        match self.menu.activate() {
            Some(Activation::RunAction(action)) => self.run_action(action),
            Some(Activation::EnterCategory) | None => Vec::new(),
        }
    }

    pub(crate) fn open_quit(&mut self) {
        self.modal = Modal::Quit(QuitDialog::new());
    }

    pub(crate) fn start_command(
        &mut self,
        action: Option<MenuAction>,
        command: Command,
        label: String,
    ) -> Effect {
        let run_id = self.command.begin(action);
        self.log.push(LogEntry::command(label));
        Effect::RunCommand { run_id, command }
    }

    fn run_action(&mut self, action: MenuAction) -> Vec<Effect> {
        if action.needs_input() {
            if let Some(flow) = InputFlow::for_action(action) {
                self.modal = Modal::Input(flow);
            }
            return Vec::new();
        }

        if action == MenuAction::Sync {
            self.fetch_id = self.fetch_id.wrapping_add(1);
            let fetch_id = self.fetch_id;
            self.log.push(LogEntry::command(action.label()));
            return vec![Effect::FetchHookManifest { fetch_id }];
        }

        let label = action.label();
        vec![self.start_command(Some(action), action.into_command(), label)]
    }

    fn on_hook_manifest(
        &mut self,
        fetch_id: u64,
        sets: Vec<spicetify::hooks::HookSet>,
    ) -> Vec<Effect> {
        if fetch_id != self.fetch_id {
            return Vec::new();
        }
        if sets.is_empty() {
            self.log.push(LogEntry::output(Severity::Error, fl!("hooks-manifest-empty")));
            return Vec::new();
        }
        self.modal = Modal::HookSelector(HookSelector::new(fetch_id, sets));
        Vec::new()
    }

    fn on_hook_sets(&mut self, fetch_id: u64, resolved: ResolvedHookSets) -> Vec<Effect> {
        if fetch_id != self.fetch_id {
            return Vec::new();
        }

        if let Some(ref version) = resolved.spotify_version {
            self.log.push(LogEntry::output(
                Severity::Info,
                fl!("tui-detected-spotify", version = version.to_string()),
            ));
        }

        if resolved.matching.is_empty() {
            let version = resolved
                .spotify_version
                .map_or_else(|| "unknown".to_string(), |version| version.to_string());
            self.log
                .push(LogEntry::output(Severity::Error, fl!("tui-no-hook-set", version = version)));
            return Vec::new();
        }

        let set = resolved.best_match().expect("matching hook sets are non-empty");
        let label = set.display_label();
        self.log.push(LogEntry::output(
            Severity::Info,
            fl!("tui-using-hook-set", version = set.hooks_version.clone(), label = label.clone()),
        ));

        let command = Command::Sync(SyncTarget::Url {
            url: set.download_url,
            checksum: set.checksum_url.map(ChecksumSource::Url),
            allow_unsigned: false,
        });
        vec![self.start_command(Some(MenuAction::Sync), command, label)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
    use spicetify::commands::PkgAction;

    fn viewport() -> Rect {
        Rect::new(0, 0, 80, 24)
    }

    fn press(state: &mut AppState, code: KeyCode) -> Vec<Effect> {
        state.update(Msg::Key(KeyEvent::new(code, KeyModifiers::NONE)), viewport())
    }

    fn run_id(effects: &[Effect]) -> u64 {
        effects
            .iter()
            .find_map(|effect| match effect {
                Effect::RunCommand { run_id, .. } => Some(*run_id),
                _ => None,
            })
            .expect("expected a command effect")
    }

    #[test]
    fn enter_opens_a_category_and_runs_its_first_action() {
        let mut state = AppState::new(true);

        let effects = press(&mut state, KeyCode::Enter);
        assert!(effects.is_empty());
        assert_eq!(state.menu.page(), crate::tui::menu::Page::Category(0));

        let effects = press(&mut state, KeyCode::Enter);
        assert_eq!(run_id(&effects), 1);
        assert_eq!(state.command.status, RunStatus::Running);
        assert_eq!(state.command.current, Some(MenuAction::Apply));

        let _effects = state.update(Msg::CommandFinished { run_id: 1, success: true }, viewport());
        assert_eq!(state.command.status, RunStatus::Ok);
        assert_eq!(state.command.current, None);
    }

    #[test]
    fn stale_command_results_are_ignored() {
        let mut state = AppState::new(true);
        let _ = press(&mut state, KeyCode::Enter);
        let effects = press(&mut state, KeyCode::Enter);
        let old_run = run_id(&effects);

        let new_run = state.command.begin(Some(MenuAction::Restore));
        let _effects =
            state.update(Msg::CommandFinished { run_id: old_run, success: true }, viewport());
        assert_eq!(state.command.status, RunStatus::Running);

        let _effects =
            state.update(Msg::CommandFinished { run_id: new_run, success: false }, viewport());
        assert_eq!(state.command.status, RunStatus::Error);
    }

    #[test]
    fn quit_dialog_toggles_and_requires_confirm() {
        let mut state = AppState::new(true);

        let _ = press(&mut state, KeyCode::Char('q'));
        assert!(matches!(&state.modal, Modal::Quit(dialog) if dialog.yes));

        let _ = press(&mut state, KeyCode::Left);
        assert!(matches!(&state.modal, Modal::Quit(dialog) if !dialog.yes));

        let _ = press(&mut state, KeyCode::Enter);
        assert!(!state.should_quit);
        assert!(matches!(state.modal, Modal::None));

        let _ = press(&mut state, KeyCode::Char('q'));
        let _ = press(&mut state, KeyCode::Enter);
        assert!(state.should_quit);
    }

    #[test]
    fn module_install_is_a_two_step_input_flow() {
        let mut state = AppState::new(true);
        state.menu.select(1);
        let _ = state.menu.activate();

        let effects = press(&mut state, KeyCode::Enter);
        assert!(effects.is_empty());
        assert!(matches!(&state.modal, Modal::Input(InputFlow::Install { id: None, .. })));

        for character in "cat".chars() {
            let _ = press(&mut state, KeyCode::Char(character));
        }
        let effects = press(&mut state, KeyCode::Enter);
        assert!(effects.is_empty());
        assert!(matches!(
            &state.modal,
            Modal::Input(InputFlow::Install { id: Some(id), .. }) if id == "cat"
        ));

        for character in "src".chars() {
            let _ = press(&mut state, KeyCode::Char(character));
        }
        let effects = press(&mut state, KeyCode::Enter);
        assert!(matches!(state.modal, Modal::None));
        let command = effects
            .iter()
            .find_map(|effect| match effect {
                Effect::RunCommand { command, .. } => Some(command),
                _ => None,
            })
            .expect("expected a command effect");
        assert!(matches!(
            command,
            Command::Pkg(PkgAction::InstallFromSource { id, source }) if id == "cat" && source == "src"
        ));
    }

    #[test]
    fn pointer_state_follows_the_last_device() {
        let mut state = AppState::new(true);
        let moved = MouseEvent {
            kind: MouseEventKind::Moved,
            column: 2,
            row: 2,
            modifiers: KeyModifiers::NONE,
        };

        let _effects = state.update(Msg::Mouse(moved), viewport());
        assert!(state.pointer_active);

        let _effects = press(&mut state, KeyCode::Enter);
        assert!(!state.pointer_active);
    }

    #[test]
    fn mouse_hover_previews_the_details() {
        let mut state = AppState::new(true);
        state.menu.select(1);
        let selected = state.menu.details(false).title;

        state.pointer_active = true;
        state.menu.on_mouse_hover(Some(2));
        let hovered = state.menu.details(true);

        assert_ne!(hovered.title, selected);
        assert_eq!(hovered.title, *state.menu.labels().get(2).expect("third menu label"));
    }

    #[test]
    fn empty_hook_manifest_is_logged_and_does_not_open_dialog() {
        let mut state = AppState::new(true);
        let effects =
            state.update(Msg::HookManifestFetched { fetch_id: 0, sets: Vec::new() }, viewport());

        assert!(effects.is_empty());
        assert!(matches!(state.modal, Modal::None));
        assert_eq!(state.log.len(), 1);
    }
}
