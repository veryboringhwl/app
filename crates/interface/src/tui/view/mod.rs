mod activity;
mod details;
mod dialogs;
mod footer;
mod header;
pub(crate) mod layout;
mod menu;

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};
use spicetify::fl;

use crate::tui::state::AppState;
use crate::tui::theme::Theme;
use crate::tui::view::layout::{MIN_TERMINAL_HEIGHT, MIN_TERMINAL_WIDTH};

pub(crate) fn draw(frame: &mut Frame<'_>, state: &AppState) {
    let layout = state.view_layout(frame.area());

    if layout.is_too_small() {
        draw_small_terminal(frame, layout.warning, &state.theme);
        return;
    }

    header::render(frame, layout.header, state);
    draw_rule(frame, layout.header_rule, &state.theme);
    menu::render(frame, &layout, state);
    details::render(frame, &layout, state);
    activity::render(frame, &layout, state);
    footer::render(frame, layout.footer, state);
    dialogs::render(frame, &layout, state);
}

fn draw_rule(frame: &mut Frame<'_>, area: Rect, theme: &Theme) {
    let width = usize::from(area.width);
    let line = Line::from(Span::styled("─".repeat(width), theme.rule()));
    frame.render_widget(Paragraph::new(line), area);
}

fn draw_small_terminal(frame: &mut Frame<'_>, area: Rect, theme: &Theme) {
    let term = frame.area();
    frame.render_widget(Clear, term);

    let lines = vec![
        Line::from(Span::styled(
            fl!("tui-term-too-small"),
            Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            fl!(
                "tui-term-too-small-detail",
                minimum = format!("{MIN_TERMINAL_WIDTH}x{MIN_TERMINAL_HEIGHT}"),
                current = format!("{}x{}", term.width, term.height)
            ),
            theme.muted(),
        )),
        Line::from(Span::styled(fl!("tui-term-too-small-hint"), theme.muted())),
    ];

    frame.render_widget(
        Paragraph::new(lines).alignment(Alignment::Center).wrap(Wrap { trim: true }),
        area,
    );
}
