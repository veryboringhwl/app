use std::fmt::Write as _;
use std::path::PathBuf;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Position;
use ratatui::style::{Color, Modifier};

use crate::tui::log::{LogEntry, Severity};
use crate::tui::menu::MenuAction;
use crate::tui::modal::{HookSelector, InputFlow, Modal, QuitDialog};
use crate::tui::state::AppState;
use crate::tui::view;

struct Scenario {
    name: &'static str,
    width: u16,
    height: u16,
    setup: fn(&mut AppState),
}

const SCENARIOS: &[Scenario] = &[
    Scenario { name: "main-80x24", width: 80, height: 24, setup: idle },
    Scenario { name: "main-45x15", width: 45, height: 15, setup: idle },
    Scenario { name: "wide-120x40", width: 120, height: 40, setup: idle },
    Scenario { name: "short-wide-140x18", width: 140, height: 18, setup: category_running },
    Scenario { name: "category-running-80x24", width: 80, height: 24, setup: category_running },
    Scenario { name: "hover-main-80x24", width: 80, height: 24, setup: hover_preview },
    Scenario { name: "config-80x24", width: 80, height: 24, setup: config_category },
    Scenario { name: "update-80x24", width: 80, height: 24, setup: update_category },
    Scenario { name: "input-80x24", width: 80, height: 24, setup: input_prompt },
    Scenario { name: "quit-dialog-80x24", width: 80, height: 24, setup: quit_dialog },
    Scenario { name: "quit-dialog-45x15", width: 45, height: 15, setup: quit_dialog },
    Scenario { name: "quit-dialog-hover-80x24", width: 80, height: 24, setup: quit_dialog_hover },
    Scenario { name: "hook-selector-45x15", width: 45, height: 15, setup: hook_selector },
    Scenario { name: "too-small-40x12", width: 40, height: 12, setup: no_setup },
];

fn idle(state: &mut AppState) {
    state.menu.select(1);
}

fn category_running(state: &mut AppState) {
    state.menu.select(0);
    let _entered = state.menu.activate();
    state.menu.select(0);
    let _run_id = state.command.begin(Some(MenuAction::Apply));
    state.log.push(LogEntry::command("Apply"));
    push_logs(state);
}

fn hover_preview(state: &mut AppState) {
    state.menu.select(1);
    state.pointer_active = true;
    state.menu.on_mouse_hover(Some(2));
}

fn config_category(state: &mut AppState) {
    state.menu.select(2);
    let _entered = state.menu.activate();
    state.menu.select(2);
}

fn update_category(state: &mut AppState) {
    state.menu.select(4);
    let _entered = state.menu.activate();
    state.menu.select(0);
}

fn input_prompt(state: &mut AppState) {
    state.modal = Modal::Input(InputFlow::Install { id: None, buffer: "catppuccin".to_string() });
}

fn quit_dialog(state: &mut AppState) {
    state.modal = Modal::Quit(QuitDialog::new());
}

fn quit_dialog_hover(state: &mut AppState) {
    state.modal = Modal::Quit(QuitDialog::new());
    state.pointer_active = true;
    state.mouse_pos = (42, 12);
}

fn hook_selector(state: &mut AppState) {
    state.modal = Modal::HookSelector(HookSelector::new(0, Vec::new()));
}

fn no_setup(_: &mut AppState) {}

fn push_logs(state: &mut AppState) {
    let entries = [
        (Severity::Info, "resolving Spotify 1.2.63"),
        (Severity::Info, "fetching hook manifest"),
        (Severity::Warn, "offline mode, using bundled hooks"),
        (Severity::Debug, "cache hit for spicetify-cli"),
        (Severity::Error, "failed to write config.toml"),
        (Severity::Info, "applied catppuccin theme"),
    ];
    for (severity, message) in entries {
        state.log.push(LogEntry::output(severity, message));
    }
}

fn render_buffer(state: &AppState, width: u16, height: u16) -> Buffer {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("create test terminal");
    let _completed = terminal.draw(|frame| view::draw(frame, state)).expect("draw frame");
    terminal.backend().buffer().clone()
}

fn to_text(buffer: &Buffer) -> String {
    let area = buffer.area;
    let mut out = String::new();
    for y in 0..area.height {
        let mut row = String::new();
        for x in 0..area.width {
            let symbol = buffer.cell(Position { x, y }).map_or(" ", ratatui::buffer::Cell::symbol);
            row.push_str(symbol);
        }
        out.push_str(row.trim_end());
        out.push('\n');
    }
    out
}

fn to_html(buffer: &Buffer) -> String {
    let area = buffer.area;
    let capacity = usize::from(area.width) * usize::from(area.height) * 48;
    let mut html = String::with_capacity(capacity);
    html.push_str("<div class=\"screen\">");
    for y in 0..area.height {
        html.push_str("<div class=\"row\">");
        for x in 0..area.width {
            let Some(cell) = buffer.cell(Position { x, y }) else { continue };
            let symbol = cell.symbol();
            if symbol.is_empty() {
                continue;
            }

            let mut fg = css_color(cell.fg, "#d4d4d4");
            let mut bg = css_color(cell.bg, "#1e1e1e");
            let modifier = cell.modifier;
            if modifier.contains(Modifier::REVERSED) {
                std::mem::swap(&mut fg, &mut bg);
            }

            let mut style = format!("color:{fg};background:{bg}");
            if modifier.contains(Modifier::BOLD) {
                style.push_str(";font-weight:700");
            }
            if modifier.contains(Modifier::DIM) {
                style.push_str(";opacity:0.65");
            }
            if modifier.contains(Modifier::ITALIC) {
                style.push_str(";font-style:italic");
            }
            if modifier.contains(Modifier::UNDERLINED) {
                style.push_str(";text-decoration:underline");
            }
            if modifier.contains(Modifier::CROSSED_OUT) {
                style.push_str(";text-decoration:line-through");
            }

            write!(html, "<span style=\"{style}\">{}</span>", escape_html(symbol))
                .expect("write html");
        }
        html.push_str("</div>");
    }
    html.push_str("</div>");
    html
}

fn escape_html(symbol: &str) -> String {
    let mut escaped = String::with_capacity(symbol.len());
    for ch in symbol.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn css_color(color: Color, reset: &str) -> String {
    match color {
        Color::Reset => reset.to_string(),
        Color::Black => "#1e1e1e".to_string(),
        Color::Red => "#e06c75".to_string(),
        Color::Green => "#98c379".to_string(),
        Color::Yellow => "#e5c07b".to_string(),
        Color::Blue => "#61afef".to_string(),
        Color::Magenta => "#c678dd".to_string(),
        Color::Cyan => "#56b6c2".to_string(),
        Color::Gray => "#abb2bf".to_string(),
        Color::DarkGray => "#5c6370".to_string(),
        Color::LightRed => "#ff8b92".to_string(),
        Color::LightGreen => "#b6e6a0".to_string(),
        Color::LightYellow => "#ffe08a".to_string(),
        Color::LightBlue => "#8ecbff".to_string(),
        Color::LightMagenta => "#e3a8f0".to_string(),
        Color::LightCyan => "#8fe3e8".to_string(),
        Color::White => "#ffffff".to_string(),
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Indexed(index) => indexed_color(index),
    }
}

fn indexed_color(index: u8) -> String {
    const ANSI16: [&str; 16] = [
        "#000000", "#cd3131", "#0dbc79", "#e5e510", "#2472c8", "#bc3fbc", "#11a8cd", "#e5e5e5",
        "#666666", "#f14c4c", "#23d18b", "#f5f543", "#3b8eea", "#d670d6", "#29b8db", "#ffffff",
    ];
    const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

    match index {
        0..=15 => ANSI16
            .get(usize::from(index))
            .copied()
            .expect("ansi index is within the 16-colour table")
            .to_string(),
        16..=231 => {
            let i = usize::from(index - 16);
            let r = CUBE.get(i / 36).copied().expect("red cube step is in range");
            let g = CUBE.get((i % 36) / 6).copied().expect("green cube step is in range");
            let b = CUBE.get(i % 6).copied().expect("blue cube step is in range");
            format!("#{r:02x}{g:02x}{b:02x}")
        }
        _ => {
            let level = 8 + (index - 232) * 10;
            format!("#{level:02x}{level:02x}{level:02x}")
        }
    }
}

fn html_page(body: &str) -> String {
    format!(
        concat!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><style>",
            "body{{margin:0;padding:24px;background:#0f0f0f;color:#d4d4d4;",
            "font:14px/18px 'Cascadia Mono','JetBrains Mono',Consolas,monospace;}}",
            "h2{{margin:28px 0 10px;font-size:13px;font-weight:600;color:#8a8a8a;",
            "letter-spacing:.08em;text-transform:uppercase;}}",
            ".screen{{display:inline-block;background:#1e1e1e;overflow:hidden;}}",
            ".row{{height:18px;line-height:18px;white-space:pre;}}",
            ".row span{{display:inline-block;height:18px;line-height:18px;vertical-align:top;}}",
            "</style></head><body>{}</body></html>"
        ),
        body
    )
}

fn preview_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tui-preview")
}

#[test]
#[ignore = "writes visual previews to target/tui-preview"]
fn write_previews() {
    let dir = preview_dir();
    std::fs::create_dir_all(&dir).expect("create preview directory");

    let mut gallery = String::new();
    for scenario in SCENARIOS {
        let mut state = AppState::new(true);
        (scenario.setup)(&mut state);
        let buffer = render_buffer(&state, scenario.width, scenario.height);

        let text = to_text(&buffer);
        println!("\n=== {} ({}x{}) ===\n{}", scenario.name, scenario.width, scenario.height, text);
        let text_path = dir.join(format!("{}.txt", scenario.name));
        std::fs::write(text_path, &text).expect("write text preview");

        let screen = to_html(&buffer);
        let html_path = dir.join(format!("{}.html", scenario.name));
        std::fs::write(html_path, html_page(&screen)).expect("write html preview");

        write!(
            gallery,
            "<h2>{} &mdash; {}x{}</h2>{}",
            scenario.name, scenario.width, scenario.height, screen
        )
        .expect("append gallery");
    }

    std::fs::write(dir.join("gallery.html"), html_page(&gallery)).expect("write gallery");
    println!("\npreviews written to {}", dir.display());
}
