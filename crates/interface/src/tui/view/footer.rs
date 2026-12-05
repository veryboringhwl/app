use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use spicetify::fl;

use crate::tui::menu::Page;
use crate::tui::modal::Modal;
use crate::tui::state::AppState;

pub(crate) fn render(frame: &mut Frame<'_>, area: Rect, state: &AppState) {
    let hints: Vec<(&str, String)> = match &state.modal {
        Modal::Input(_) => vec![("esc", fl!("tui-hint-cancel")), ("enter", fl!("tui-hint-submit"))],
        modal if modal.is_open() => return,
        _ if matches!(state.menu.page(), Page::Category(_)) => vec![
            ("↑↓", fl!("tui-hint-move")),
            ("enter", fl!("tui-hint-select")),
            ("esc", fl!("tui-hint-back")),
            ("q", fl!("tui-hint-quit")),
        ],
        _ => vec![
            ("↑↓", fl!("tui-hint-move")),
            ("enter", fl!("tui-hint-select")),
            ("^L", fl!("tui-hint-clear")),
            ("q", fl!("tui-hint-quit")),
        ],
    };

    let theme = &state.theme;
    let mut spans = Vec::with_capacity(hints.len() * 3);
    for (index, (key, description)) in hints.iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled(" · ", theme.rule()));
        }
        spans.push(Span::styled(*key, theme.secondary()));
        spans.push(Span::styled(format!(" {description}"), theme.muted()));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}
