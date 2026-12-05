use ratatui::Frame;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use spicetify::fl;

use crate::tui::menu::{CATEGORIES, Page};
use crate::tui::state::AppState;
use crate::tui::theme::{BACK_MARKER, MENU_MARKER};
use crate::tui::view::layout::ViewLayout;

pub(crate) fn render(frame: &mut Frame<'_>, layout: &ViewLayout, state: &AppState) {
    let theme = &state.theme;
    let title = match state.menu.page() {
        Page::Main => Line::from(Span::styled(fl!("tui-label-categories"), theme.label())),
        Page::Category(index) => {
            let name = CATEGORIES.get(index).map_or_else(
                || "ACTIONS".to_string(),
                |category| category.id.label().to_uppercase(),
            );
            Line::from(vec![
                Span::styled(format!("{BACK_MARKER} "), theme.accent()),
                Span::styled(name, theme.label()),
            ])
        }
    };
    frame.render_widget(Paragraph::new(title), layout.menu_label);

    let labels = state.menu.labels();
    if labels.is_empty() || layout.menu_items.height == 0 {
        return;
    }

    let visible = usize::from(layout.menu_items.height);
    let (start, end) = state.menu.visible_range(visible);
    let active = state.menu.active_index(state.pointer_active);
    let lines: Vec<Line<'_>> = labels
        .get(start..end)
        .unwrap_or(&[])
        .iter()
        .enumerate()
        .map(|(offset, label)| {
            if start + offset == active {
                Line::from(vec![
                    Span::styled(format!("{MENU_MARKER} "), theme.accent()),
                    Span::styled(label.clone(), theme.accent()),
                ])
            } else {
                Line::from(Span::styled(format!("  {label}"), theme.secondary()))
            }
        })
        .collect();

    frame.render_widget(Paragraph::new(lines), layout.menu_items);
}
