use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use spicetify::fl;

use crate::tui::command::RunStatus;
use crate::tui::modal::Modal;
use crate::tui::state::AppState;
use crate::tui::theme::Theme;
use crate::tui::view::layout::ViewLayout;

pub(crate) fn render(frame: &mut Frame<'_>, layout: &ViewLayout, state: &AppState) {
    let theme = &state.theme;
    let label = if matches!(state.modal, Modal::Input(_)) {
        fl!("tui-label-input")
    } else {
        fl!("tui-label-details")
    };
    frame.render_widget(Paragraph::new(Span::styled(label, theme.label())), layout.details_label);

    if layout.details.height == 0 {
        return;
    }

    if let Modal::Input(flow) = &state.modal {
        let line = Line::from(vec![
            Span::styled(flow.prompt(), theme.muted()),
            Span::raw(" "),
            Span::styled(format!("{}█", flow.buffer()), theme.accent()),
        ]);
        frame.render_widget(Paragraph::new(line), Rect { height: 1, ..layout.details });
        if layout.details.height > 2 {
            frame.render_widget(
                Paragraph::new(Span::styled(
                    format!("esc {} · enter {}", fl!("tui-hint-cancel"), fl!("tui-hint-submit")),
                    theme.muted(),
                )),
                Rect {
                    x: layout.details.x,
                    y: layout.details.y + 2,
                    width: layout.details.width,
                    height: 1,
                },
            );
        }
        return;
    }

    let details = state.menu.details(state.pointer_active);
    let mut lines: Vec<Line<'_>> = Vec::new();
    if !details.title.is_empty() {
        lines.push(Line::from(Span::styled(details.title, theme.primary())));
    }
    if !details.description.is_empty() {
        lines.push(Line::from(Span::styled(details.description, theme.muted())));
    }

    if let Some(current) = state.command.current {
        let (glyph, style) = match state.command.status {
            RunStatus::Ok => ("✓", Style::default().fg(theme.success)),
            RunStatus::Error => ("✕", Style::default().fg(theme.error)),
            RunStatus::Running => {
                (Theme::spinner(state.spinner_frame), Style::default().fg(theme.accent))
            }
            RunStatus::Idle => ("•", theme.muted()),
        };
        let runtime = state.command.started_at.map_or_else(
            || "…".to_string(),
            |started| format!("{:.1}s", started.elapsed().as_secs_f64()),
        );

        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled(format!("{glyph} "), style),
            Span::styled(current.label(), theme.secondary()),
            Span::styled("  ·  ", theme.rule()),
            Span::styled(runtime, theme.muted()),
        ]));
    }

    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), layout.details);
}
