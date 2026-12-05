use ratatui::Frame;
use ratatui::layout::{Alignment, Position, Rect};
use ratatui::text::Span;
use ratatui::widgets::Paragraph;
use spicetify::fl;

use super::chrome;
use crate::tui::modal::QuitDialog;
use crate::tui::state::AppState;
use crate::tui::view::layout::DialogLayout;

pub(super) fn render(
    frame: &mut Frame<'_>,
    dialog: DialogLayout,
    state: &AppState,
    quit: &QuitDialog,
) {
    chrome(frame, dialog, state, &fl!("tui-quit-title"));
    let theme = &state.theme;

    frame.render_widget(
        Paragraph::new(Span::styled(fl!("tui-quit-confirm"), theme.secondary()))
            .alignment(Alignment::Center),
        Rect {
            x: dialog.inner.x,
            y: dialog.inner.y.saturating_add(1),
            width: dialog.inner.width,
            height: 1,
        },
    );

    let pointer = state.pointer_active;
    let position = Position::new(state.mouse_pos.0, state.mouse_pos.1);
    let hover_yes = pointer && dialog.yes.is_some_and(|rect| rect.contains(position));
    let hover_no = pointer && dialog.no.is_some_and(|rect| rect.contains(position));

    let yes_style = if pointer {
        if hover_yes { theme.accent() } else { theme.muted() }
    } else if quit.yes {
        theme.accent()
    } else {
        theme.muted()
    };
    let no_style = if pointer {
        if hover_no { theme.accent() } else { theme.muted() }
    } else if quit.yes {
        theme.muted()
    } else {
        theme.accent()
    };

    let yes = fl!("tui-quit-yes");
    let no = fl!("tui-quit-no");
    if let Some(rect) = dialog.yes {
        button(frame, rect, &yes, yes_style);
    }
    if let Some(rect) = dialog.no {
        button(frame, rect, &no, no_style);
    }
}

fn button(frame: &mut Frame<'_>, area: Rect, label: &str, style: ratatui::style::Style) {
    frame.render_widget(
        Paragraph::new(Span::styled(label, style)).alignment(Alignment::Center),
        area,
    );
}
