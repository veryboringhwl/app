mod hook_selector;
mod quit;

use ratatui::Frame;
use ratatui::layout::Position;
use ratatui::style::Style;
use ratatui::text::Span;
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::tui::modal::Modal;
use crate::tui::state::AppState;
use crate::tui::theme::CLOSE_MARKER;
use crate::tui::view::layout::{DialogLayout, ViewLayout};

pub(crate) fn render(frame: &mut Frame<'_>, layout: &ViewLayout, state: &AppState) {
    let Some(dialog) = layout.dialog() else {
        return;
    };
    match &state.modal {
        Modal::Quit(quit) => quit::render(frame, dialog, state, quit),
        Modal::HookSelector(selector) => hook_selector::render(frame, dialog, state, selector),
        Modal::None | Modal::Input(_) => {}
    }
}

fn chrome(frame: &mut Frame<'_>, dialog: DialogLayout, state: &AppState, title: &str) {
    frame.render_widget(Clear, dialog.outer);
    let theme = &state.theme;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(Style::default().fg(theme.accent))
        .title(format!(" {title} "))
        .title_style(theme.accent());
    frame.render_widget(block, dialog.outer);

    let hovered = state.pointer_active
        && dialog.close.contains(Position::new(state.mouse_pos.0, state.mouse_pos.1));
    let style = if hovered { theme.accent() } else { theme.muted() };
    frame.render_widget(
        Paragraph::new(Span::styled(format!(" {CLOSE_MARKER} "), style)),
        dialog.close,
    );
}
