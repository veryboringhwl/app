use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;

pub(crate) const MENU_MARKER: &str = "❯";
pub(crate) const BACK_MARKER: &str = "❮";
pub(crate) const CLOSE_MARKER: &str = "✕";
pub(crate) const STATUS_DOT: &str = "●";

pub(crate) const SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

#[derive(Debug, Clone, Copy)]
pub(crate) struct Theme {
    pub(crate) accent: Color,
    pub(crate) text: Color,
    pub(crate) text_secondary: Color,
    pub(crate) text_muted: Color,
    pub(crate) rule: Color,
    pub(crate) info: Color,
    pub(crate) success: Color,
    pub(crate) warning: Color,
    pub(crate) error: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            accent: Color::Rgb(0xFF, 0x64, 0x37),
            text: Color::Rgb(0xE6, 0xE6, 0xE6),
            text_secondary: Color::Rgb(0xA8, 0xA8, 0xA8),
            text_muted: Color::Rgb(0x74, 0x74, 0x74),
            rule: Color::Rgb(0x33, 0x33, 0x33),
            info: Color::Rgb(0x6C, 0xB6, 0xFF),
            success: Color::Rgb(0x04, 0xB5, 0x75),
            warning: Color::Rgb(0xEC, 0xFD, 0x65),
            error: Color::Rgb(0xFF, 0x6B, 0x6B),
        }
    }
}

impl Theme {
    pub(crate) fn accent(&self) -> Style {
        Style::default().fg(self.accent).add_modifier(Modifier::BOLD)
    }

    pub(crate) fn label(&self) -> Style {
        Style::default().fg(self.text_muted).add_modifier(Modifier::BOLD)
    }

    pub(crate) fn rule(&self) -> Style {
        Style::default().fg(self.rule)
    }

    pub(crate) fn primary(&self) -> Style {
        Style::default().fg(self.text).add_modifier(Modifier::BOLD)
    }

    pub(crate) fn secondary(&self) -> Style {
        Style::default().fg(self.text_secondary)
    }

    pub(crate) fn muted(&self) -> Style {
        Style::default().fg(self.text_muted)
    }

    pub(crate) fn status_dot(&self, running: bool) -> Span<'static> {
        if running {
            Span::styled(STATUS_DOT, Style::default().fg(self.success))
        } else {
            Span::styled(STATUS_DOT, Style::default().fg(self.text_muted))
        }
    }

    pub(crate) fn spinner(frame: usize) -> &'static str {
        SPINNER_FRAMES.get(frame % SPINNER_FRAMES.len()).copied().unwrap_or("⠋")
    }
}
