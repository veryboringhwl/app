use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState};
use spicetify::fl;

use crate::tui::log::{LogKind, Severity};
use crate::tui::state::AppState;
use crate::tui::view::layout::ViewLayout;

pub(crate) fn render(frame: &mut Frame<'_>, layout: &ViewLayout, state: &AppState) {
    let theme = &state.theme;
    let label = fl!("tui-label-activity");
    let label_width = Line::from(label.as_str()).width();
    let width = usize::from(layout.activity_label.width);
    let clear_width = usize::from(layout.clear_button.width);
    let text_width = width.saturating_sub(clear_width);
    let rule_width = text_width.saturating_sub(label_width + 2);

    let line = Line::from(vec![
        Span::styled(label, theme.label()),
        Span::styled(format!(" {}", "─".repeat(rule_width)), theme.rule()),
        Span::raw(" "),
    ]);
    let label_area = Rect {
        x: layout.activity_label.x,
        y: layout.activity_label.y,
        width: layout.activity_label.width.saturating_sub(layout.clear_button.width),
        height: 1,
    };
    frame.render_widget(Paragraph::new(line), label_area);

    let hovered = state.pointer_active
        && layout.clear_button.contains(Position::new(state.mouse_pos.0, state.mouse_pos.1));
    let clear_style = if hovered { theme.accent() } else { theme.muted() };
    frame.render_widget(
        Paragraph::new(Span::styled(fl!("tui-clear-activity"), clear_style)),
        layout.clear_button,
    );

    let visible = usize::from(layout.activity.height);
    if visible == 0 {
        return;
    }

    let entries = state.log.visible(visible);
    if entries.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(fl!("tui-empty-activity"), theme.muted())),
            layout.activity,
        );
        return;
    }

    let lines: Vec<Line<'_>> = entries
        .iter()
        .map(|entry| {
            if entry.kind == LogKind::Command {
                return Line::from(Span::styled(format!(">>> {}", entry.message), theme.accent()));
            }
            let level_style = Style::default().fg(match entry.severity {
                Severity::Error => theme.error,
                Severity::Warn => theme.warning,
                Severity::Info => theme.info,
                Severity::Debug | Severity::Trace => theme.text_muted,
            });
            let message_style = match entry.severity {
                Severity::Error => Style::default().fg(theme.error),
                Severity::Warn => Style::default().fg(theme.warning),
                Severity::Info | Severity::Debug | Severity::Trace => theme.secondary(),
            };
            Line::from(vec![
                Span::styled(format!("{:<6}", entry.severity.label()), level_style),
                Span::styled(&entry.message, message_style),
            ])
        })
        .collect();

    frame.render_widget(Paragraph::new(lines), layout.activity);
    render_scrollbar(frame, layout.activity, state, visible);
}

fn render_scrollbar(frame: &mut Frame<'_>, area: Rect, state: &AppState, visible: usize) {
    let total = state.log.len();
    if total <= visible {
        return;
    }
    let scrollbar_area =
        Rect { x: area.x + area.width.saturating_sub(1), y: area.y, width: 1, height: area.height };
    let max_scroll = total.saturating_sub(visible);
    let position = max_scroll.saturating_sub(state.log.scroll()).min(max_scroll);
    let mut scrollbar_state = ScrollbarState::new(max_scroll).position(position);
    frame.render_stateful_widget(
        Scrollbar::new(ScrollbarOrientation::VerticalRight),
        scrollbar_area,
        &mut scrollbar_state,
    );
}
