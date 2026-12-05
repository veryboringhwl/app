use ratatui::Frame;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use spicetify::fl;

use super::chrome;
use crate::tui::modal::HookSelector;
use crate::tui::state::AppState;
use crate::tui::theme::MENU_MARKER;
use crate::tui::view::layout::DialogLayout;

pub(super) fn render(
    frame: &mut Frame<'_>,
    dialog: DialogLayout,
    state: &AppState,
    selector: &HookSelector,
) {
    chrome(frame, dialog, state, &fl!("tui-hook-title"));
    let theme = &state.theme;
    let Some(list) = dialog.list else {
        return;
    };

    let labels = selector.labels();
    let (start, end) = selector.visible_range(usize::from(list.height));
    let lines: Vec<Line<'_>> = labels
        .get(start..end)
        .unwrap_or(&[])
        .iter()
        .enumerate()
        .map(|(offset, label)| {
            if start + offset == selector.selected {
                Line::from(vec![
                    Span::styled(format!("{MENU_MARKER} "), theme.accent()),
                    Span::styled(label.clone(), theme.accent()),
                ])
            } else {
                Line::from(Span::styled(format!("  {label}"), theme.secondary()))
            }
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), list);

    if let Some(hint) = dialog.hint {
        frame.render_widget(
            Paragraph::new(Span::styled("↑↓ move   enter select   esc cancel", theme.muted())),
            hint,
        );
    }
}
