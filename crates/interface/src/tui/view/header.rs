use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use spicetify::fl;

use crate::tui::state::AppState;

pub(crate) fn render(frame: &mut Frame<'_>, area: Rect, state: &AppState) {
    let theme = &state.theme;
    let label =
        if state.daemon_running { fl!("tui-daemon-running") } else { fl!("tui-daemon-stopped") };
    let status = Line::from(vec![
        theme.status_dot(state.daemon_running),
        Span::styled(format!(" {label}"), theme.secondary()),
    ]);
    let status_width = u16::try_from(status.width()).unwrap_or(u16::MAX).saturating_add(1);
    let [brand_area, status_area] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(status_width)]).areas::<2>(area);

    let brand = Line::from(vec![
        Span::styled("Spicetify", theme.accent()),
        Span::raw("  "),
        Span::styled(format!("v{}", spicetify::VERSION), theme.muted()),
    ]);
    frame.render_widget(Paragraph::new(brand), brand_area);
    frame.render_widget(Paragraph::new(status).alignment(Alignment::Right), status_area);
}
