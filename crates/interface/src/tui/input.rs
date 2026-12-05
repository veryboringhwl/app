use crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Position;
use spicetify::commands::{ChecksumSource, Command, SyncTarget};

use crate::tui::effect::Effect;
use crate::tui::menu::MenuAction;
use crate::tui::modal::Modal;
use crate::tui::state::AppState;
use crate::tui::view::layout;

impl AppState {
    pub(crate) fn handle_key(
        &mut self,
        key: KeyEvent,
        viewport: ratatui::layout::Rect,
    ) -> Vec<Effect> {
        if key.kind != KeyEventKind::Press {
            return Vec::new();
        }

        self.pointer_active = false;
        let layout = self.view_layout(viewport);
        if layout.is_too_small() {
            let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            if key.code == KeyCode::Char('q') || (is_ctrl && key.code == KeyCode::Char('c')) {
                self.should_quit = true;
            }
            return Vec::new();
        }

        match &mut self.modal {
            Modal::Quit(dialog) => {
                let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                match key.code {
                    KeyCode::Char('c') if is_ctrl => self.should_quit = true,
                    KeyCode::Left | KeyCode::Right | KeyCode::Tab => dialog.toggle(),
                    KeyCode::Enter | KeyCode::Char('y') => {
                        if dialog.yes {
                            self.should_quit = true;
                        } else {
                            self.modal = Modal::None;
                        }
                    }
                    _ => self.modal = Modal::None,
                }
                Vec::new()
            }
            Modal::HookSelector(_) => self.handle_hook_selector_key(key, layout.hook_list_height()),
            Modal::Input(_) => self.handle_input_key(key),
            Modal::None => self.handle_main_key(key, &layout),
        }
    }

    fn handle_main_key(&mut self, key: KeyEvent, layout: &layout::ViewLayout) -> Vec<Effect> {
        let is_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let menu_visible = layout.menu_items.height.max(1) as usize;
        let log_visible = layout.activity.height as usize;

        match key.code {
            KeyCode::Char('c') if is_ctrl => {
                self.open_quit();
                Vec::new()
            }
            KeyCode::Char('q') => {
                self.open_quit();
                Vec::new()
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.menu.move_by(-1);
                self.menu.ensure_visible(menu_visible);
                Vec::new()
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.menu.move_by(1);
                self.menu.ensure_visible(menu_visible);
                Vec::new()
            }
            KeyCode::Home => {
                self.menu.select_first();
                Vec::new()
            }
            KeyCode::End => {
                self.menu.select_last();
                self.menu.ensure_visible(menu_visible);
                Vec::new()
            }
            KeyCode::Char('l') if is_ctrl => {
                self.log.clear();
                Vec::new()
            }
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Enter => self.activate_selected(),
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Esc => {
                let _changed = self.menu.go_back();
                Vec::new()
            }
            KeyCode::PageUp => {
                self.log.scroll_up(log_visible);
                Vec::new()
            }
            KeyCode::PageDown => {
                self.log.scroll_down();
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn handle_hook_selector_key(&mut self, key: KeyEvent, visible: usize) -> Vec<Effect> {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                if let Modal::HookSelector(selector) = &mut self.modal {
                    selector.move_by(-1, visible);
                }
                Vec::new()
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Modal::HookSelector(selector) = &mut self.modal {
                    selector.move_by(1, visible);
                }
                Vec::new()
            }
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => {
                let Modal::HookSelector(selector) = self.modal.take() else {
                    return Vec::new();
                };
                if selector.is_auto_detect() {
                    return vec![Effect::ResolveHookSets {
                        fetch_id: selector.fetch_id,
                        sets: selector.sets,
                    }];
                }
                let Some(set) = selector.selected_set() else {
                    return Vec::new();
                };
                let command = Command::Sync(SyncTarget::Url {
                    url: set.download_url.clone(),
                    checksum: set.checksum_url.clone().map(ChecksumSource::Url),
                    allow_unsigned: false,
                });
                let label = set.display_label();
                vec![self.start_command(Some(MenuAction::Sync), command, label)]
            }
            KeyCode::Esc | KeyCode::Char('h') | KeyCode::Left => {
                self.modal = Modal::None;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn handle_input_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let Modal::Input(flow) = &mut self.modal else {
            return Vec::new();
        };

        match key.code {
            KeyCode::Esc => {
                self.modal = Modal::None;
                Vec::new()
            }
            KeyCode::Enter => {
                let Some((command, label)) = flow.submit() else {
                    return Vec::new();
                };
                let action = flow.action();
                self.modal = Modal::None;
                vec![self.start_command(Some(action), command, label)]
            }
            KeyCode::Backspace => {
                flow.backspace();
                Vec::new()
            }
            KeyCode::Char(character)
                if key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT =>
            {
                flow.buffer_mut().push(character);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn handle_mouse(
        &mut self,
        mouse: MouseEvent,
        viewport: ratatui::layout::Rect,
    ) -> Vec<Effect> {
        self.mouse_pos = (mouse.column, mouse.row);
        self.pointer_active = true;
        let layout = self.view_layout(viewport);
        if layout.is_too_small() {
            return Vec::new();
        }

        match &mut self.modal {
            Modal::Quit(_) => {
                if !matches!(mouse.kind, MouseEventKind::Up(MouseButton::Left)) {
                    return Vec::new();
                }
                let Some(dialog) = layout.dialog() else {
                    return Vec::new();
                };
                let position = Position::new(mouse.column, mouse.row);
                if dialog.yes.is_some_and(|rect| rect.contains(position)) {
                    self.should_quit = true;
                } else if dialog.no.is_some_and(|rect| rect.contains(position))
                    || dialog.close.contains(position)
                    || !dialog.outer.contains(position)
                {
                    self.modal = Modal::None;
                }
                Vec::new()
            }
            Modal::HookSelector(_) => {
                if matches!(mouse.kind, MouseEventKind::Up(MouseButton::Left)) {
                    let Some(dialog) = layout.dialog() else {
                        return Vec::new();
                    };
                    let position = Position::new(mouse.column, mouse.row);
                    if dialog.close.contains(position) || !dialog.outer.contains(position) {
                        self.modal = Modal::None;
                    }
                }
                Vec::new()
            }
            Modal::Input(_) => {
                if matches!(mouse.kind, MouseEventKind::Up(MouseButton::Left)) {
                    self.modal = Modal::None;
                }
                Vec::new()
            }
            Modal::None => self.handle_main_mouse(mouse, &layout),
        }
    }

    fn handle_main_mouse(&mut self, mouse: MouseEvent, layout: &layout::ViewLayout) -> Vec<Effect> {
        let position = Position::new(mouse.column, mouse.row);
        let menu_visible = layout.menu_items.height.max(1) as usize;

        match mouse.kind {
            MouseEventKind::ScrollDown => {
                if layout.menu_items.contains(position) {
                    self.menu.scroll_by(3, menu_visible);
                } else if layout.activity.contains(position) {
                    self.log.scroll_down();
                }
                Vec::new()
            }
            MouseEventKind::ScrollUp => {
                if layout.menu_items.contains(position) {
                    self.menu.scroll_by(-3, menu_visible);
                } else if layout.activity.contains(position) {
                    self.log.scroll_up(layout.activity.height as usize);
                }
                Vec::new()
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if layout.clear_button.contains(position) {
                    self.log.clear();
                } else if layout.menu_label.contains(position) {
                    let _changed = self.menu.go_back();
                    self.mouse_pos = (mouse.column, mouse.row);
                } else if layout.menu_items.contains(position) {
                    let row = usize::from(mouse.row.saturating_sub(layout.menu_items.y));
                    if let Some(index) = self.menu.index_at_visible_row(row) {
                        self.menu.select(index);
                        return self.activate_selected();
                    }
                }
                Vec::new()
            }
            MouseEventKind::Up(MouseButton::Right) => {
                let _changed = self.menu.go_back();
                Vec::new()
            }
            MouseEventKind::Moved => {
                let hovered = if layout.menu_items.contains(position) {
                    let row = usize::from(mouse.row.saturating_sub(layout.menu_items.y));
                    self.menu.index_at_visible_row(row)
                } else {
                    None
                };
                self.menu.on_mouse_hover(hovered);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }
}
