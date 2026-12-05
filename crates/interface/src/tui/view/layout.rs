use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Line;
use spicetify::fl;

use crate::tui::modal::ModalKind;

pub(crate) const MIN_TERMINAL_WIDTH: u16 = 45;
pub(crate) const MIN_TERMINAL_HEIGHT: u16 = 15;

const MAX_CONTENT_WIDTH: u16 = 100;
const MAX_SHORT_CONTENT_WIDTH: u16 = 140;
const SHORT_HEIGHT_THRESHOLD: u16 = 20;
const HEADER_HEIGHT: u16 = 1;
const RULE_HEIGHT: u16 = 1;
const FOOTER_HEIGHT: u16 = 1;
const ACTIVITY_MIN_ROWS: u16 = 4;
const MENU_WIDTH_PERCENT: u16 = 24;
const MENU_MIN_WIDTH: u16 = 16;
const MENU_MAX_WIDTH: u16 = 30;
const COLUMN_GAP: u16 = 3;
const WARNING_HEIGHT: u16 = 3;
const DETAILS_MIN_HEIGHT: u16 = 6;

const QUIT_WIDTH: u16 = 44;
const QUIT_HEIGHT: u16 = 7;
const HOOK_WIDTH: u16 = 60;
const HOOK_HEIGHT: u16 = 18;
const CLOSE_WIDTH: u16 = 3;
const DIALOG_PADDING: u16 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayoutMode {
    TooSmall,
    Normal,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct DialogLayout {
    pub(crate) outer: Rect,
    pub(crate) inner: Rect,
    pub(crate) close: Rect,
    pub(crate) yes: Option<Rect>,
    pub(crate) no: Option<Rect>,
    pub(crate) list: Option<Rect>,
    pub(crate) hint: Option<Rect>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ViewLayout {
    pub(crate) mode: LayoutMode,
    pub(crate) header: Rect,
    pub(crate) header_rule: Rect,
    pub(crate) menu_label: Rect,
    pub(crate) menu_items: Rect,
    pub(crate) details_label: Rect,
    pub(crate) details: Rect,
    pub(crate) activity_label: Rect,
    pub(crate) activity: Rect,
    pub(crate) footer: Rect,
    pub(crate) clear_button: Rect,
    pub(crate) warning: Rect,
    pub(crate) dialog: Option<DialogLayout>,
}

impl ViewLayout {
    pub(crate) fn is_too_small(&self) -> bool {
        self.mode == LayoutMode::TooSmall
    }

    pub(crate) fn dialog(&self) -> Option<DialogLayout> {
        self.dialog
    }

    pub(crate) fn hook_list_height(&self) -> usize {
        self.dialog.and_then(|dialog| dialog.list).map_or(1, |list| list.height.max(1) as usize)
    }
}

pub(crate) fn compute(
    area: Rect,
    menu_rows: u16,
    menu_label_width: u16,
    modal: ModalKind,
) -> ViewLayout {
    if area.width < MIN_TERMINAL_WIDTH || area.height < MIN_TERMINAL_HEIGHT {
        return ViewLayout::too_small(area);
    }

    let max_width = if area.height <= SHORT_HEIGHT_THRESHOLD {
        MAX_SHORT_CONTENT_WIDTH
    } else {
        MAX_CONTENT_WIDTH
    };

    ViewLayout::normal(area, max_width, menu_rows, menu_label_width, modal)
}

impl ViewLayout {
    fn too_small(area: Rect) -> Self {
        let warning_width = area.width.min(MIN_TERMINAL_WIDTH);
        let warning_height = area.height.min(WARNING_HEIGHT);
        let warning = Rect {
            x: area.x + area.width.saturating_sub(warning_width) / 2,
            y: area.y + area.height.saturating_sub(warning_height) / 2,
            width: warning_width,
            height: warning_height,
        };

        Self {
            mode: LayoutMode::TooSmall,
            header: Rect::default(),
            header_rule: Rect::default(),
            menu_label: Rect::default(),
            menu_items: Rect::default(),
            details_label: Rect::default(),
            details: Rect::default(),
            activity_label: Rect::default(),
            activity: Rect::default(),
            footer: Rect::default(),
            clear_button: Rect::default(),
            warning,
            dialog: None,
        }
    }

    fn normal(
        area: Rect,
        max_width: u16,
        menu_rows: u16,
        menu_label_width: u16,
        modal: ModalKind,
    ) -> Self {
        let content = content_area(area, max_width);
        let gap = u16::from(content.height >= 18);
        let body_wanted = menu_rows.saturating_add(2).max(DETAILS_MIN_HEIGHT);
        let reserved = HEADER_HEIGHT + RULE_HEIGHT + gap + 1 + FOOTER_HEIGHT + ACTIVITY_MIN_ROWS;
        let body_height = body_wanted.min(content.height.saturating_sub(reserved).max(1));
        let activity_rows =
            content.height.saturating_sub(reserved - ACTIVITY_MIN_ROWS + body_height);

        let [header, header_rule, _, body, activity_label, activity, footer] = Layout::vertical([
            Constraint::Length(HEADER_HEIGHT),
            Constraint::Length(RULE_HEIGHT),
            Constraint::Length(gap),
            Constraint::Length(body_height),
            Constraint::Length(1),
            Constraint::Length(activity_rows),
            Constraint::Length(FOOTER_HEIGHT),
        ])
        .areas::<7>(content);

        let (menu_label, menu_items, details_label, details) =
            split_columns(content.x, body, content.width, menu_label_width);

        let clear_width =
            u16::try_from(Line::from(fl!("tui-clear-activity")).width()).unwrap_or(u16::MAX);
        let clear_button = Rect {
            x: activity_label.x + activity_label.width.saturating_sub(clear_width),
            y: activity_label.y,
            width: clear_width.min(activity_label.width),
            height: 1,
        };

        Self {
            mode: LayoutMode::Normal,
            header,
            header_rule,
            menu_label,
            menu_items,
            details_label,
            details,
            activity_label,
            activity,
            footer,
            clear_button,
            warning: Rect::default(),
            dialog: dialog_layout(area, modal),
        }
    }
}

fn menu_width(width: u16, menu_label_width: u16) -> u16 {
    (width * MENU_WIDTH_PERCENT / 100)
        .max(menu_label_width.saturating_add(2))
        .clamp(MENU_MIN_WIDTH, MENU_MAX_WIDTH)
        .min(width.saturating_sub(COLUMN_GAP + 16))
}

fn split_columns(
    x: u16,
    body: Rect,
    width: u16,
    menu_label_width: u16,
) -> (Rect, Rect, Rect, Rect) {
    let menu_width = menu_width(width, menu_label_width);
    let details_width = width.saturating_sub(menu_width + COLUMN_GAP);
    let details_x = x + menu_width + COLUMN_GAP;

    let menu_label = Rect { x, y: body.y, width: menu_width, height: 1 };
    let menu_items = Rect {
        x,
        y: body.y.saturating_add(1),
        width: menu_width,
        height: body.height.saturating_sub(1),
    };
    let details_label = Rect { x: details_x, y: body.y, width: details_width, height: 1 };
    let details = Rect {
        x: details_x,
        y: body.y.saturating_add(1),
        width: details_width,
        height: body.height.saturating_sub(1),
    };

    (menu_label, menu_items, details_label, details)
}

fn dialog_layout(area: Rect, modal: ModalKind) -> Option<DialogLayout> {
    match modal {
        ModalKind::None | ModalKind::Input => None,
        ModalKind::Quit => Some(quit_layout(area)),
        ModalKind::HookSelector => Some(hook_layout(area)),
    }
}

fn quit_layout(area: Rect) -> DialogLayout {
    let outer = centered(area, QUIT_WIDTH, QUIT_HEIGHT);
    let inner = inset(outer);
    let close = Rect {
        x: inner.x + inner.width.saturating_sub(CLOSE_WIDTH),
        y: inner.y,
        width: CLOSE_WIDTH.min(inner.width),
        height: 1,
    };
    let left_pad = inner.width.saturating_sub(16) / 2;
    let button_y = inner.y.saturating_add(3);
    let yes = Rect { x: inner.x + left_pad, y: button_y, width: 6, height: 1 };
    let no = Rect { x: inner.x + left_pad + 8, y: button_y, width: 8, height: 1 };

    DialogLayout { outer, inner, close, yes: Some(yes), no: Some(no), list: None, hint: None }
}

fn hook_layout(area: Rect) -> DialogLayout {
    let outer = centered(area, HOOK_WIDTH, HOOK_HEIGHT);
    let inner = inset(outer);
    let close = Rect {
        x: inner.x + inner.width.saturating_sub(CLOSE_WIDTH),
        y: inner.y,
        width: CLOSE_WIDTH.min(inner.width),
        height: 1,
    };
    let content = Rect {
        x: outer.x.saturating_add(DIALOG_PADDING),
        y: outer.y.saturating_add(1),
        width: outer.width.saturating_sub(DIALOG_PADDING * 2),
        height: outer.height.saturating_sub(2),
    };
    let show_hint = content.height >= 3;
    let reserved = u16::from(show_hint);
    let list = Rect {
        x: content.x,
        y: content.y,
        width: content.width,
        height: content.height.saturating_sub(reserved * 2),
    };
    let hint = show_hint.then(|| Rect {
        x: content.x,
        y: content.y + content.height.saturating_sub(1),
        width: content.width,
        height: 1,
    });

    DialogLayout { outer, inner, close, yes: None, no: None, list: Some(list), hint }
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width.saturating_sub(2)).max(1);
    let height = height.min(area.height.saturating_sub(2)).max(1);
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    }
}

fn inset(area: Rect) -> Rect {
    Rect {
        x: area.x.saturating_add(1),
        y: area.y.saturating_add(1),
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(2),
    }
}

fn content_area(term: Rect, max_width: u16) -> Rect {
    let horizontal_margin: u16 = if term.width >= 160 {
        4
    } else if term.width >= 120 {
        2
    } else {
        1
    };
    let vertical_margin = u16::from(term.height >= 24);

    let available_width = term.width.saturating_sub(horizontal_margin.saturating_mul(2));
    let width = available_width.min(max_width);
    let x = term.x + term.width.saturating_sub(width) / 2;

    Rect {
        x,
        y: term.y.saturating_add(vertical_margin),
        width: width.max(1),
        height: term.height.saturating_sub(vertical_margin.saturating_mul(2)).max(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: u16, height: u16) -> Rect {
        Rect::new(0, 0, width, height)
    }

    #[test]
    fn terminals_below_the_minimum_show_only_the_warning() {
        let layout =
            compute(area(MIN_TERMINAL_WIDTH - 1, MIN_TERMINAL_HEIGHT - 1), 4, 10, ModalKind::None);

        assert!(layout.is_too_small());
        assert_eq!(layout.menu_items, Rect::default());
        assert_eq!(layout.activity, Rect::default());
        assert!(layout.warning.width > 0);
        assert!(layout.warning.height > 0);
    }

    #[test]
    fn minimum_terminal_has_usable_sections() {
        let layout = compute(area(MIN_TERMINAL_WIDTH, MIN_TERMINAL_HEIGHT), 4, 10, ModalKind::None);

        assert_eq!(layout.mode, LayoutMode::Normal);
        assert!(layout.menu_items.height >= 4);
        assert!(layout.activity.height >= ACTIVITY_MIN_ROWS);
        assert!(layout.footer.y >= layout.activity.y + layout.activity.height);
    }

    #[test]
    fn columns_do_not_overlap_and_details_takes_the_rest() {
        let layout = compute(area(80, 24), 4, 10, ModalKind::None);

        assert_eq!(layout.menu_label.y, layout.details_label.y);
        assert!(layout.menu_label.x + layout.menu_label.width < layout.details_label.x);
        assert!(layout.details.width > layout.menu_label.width);
        assert_eq!(layout.menu_items.y, layout.menu_label.y + 1);
        assert_eq!(layout.details.y, layout.details_label.y + 1);
    }

    #[test]
    fn long_labels_widen_the_menu_column() {
        let short = compute(area(80, 24), 4, 10, ModalKind::None);
        let long = compute(area(80, 24), 4, 26, ModalKind::None);

        assert!(long.menu_label.width > short.menu_label.width);
        assert!(long.details.width > 0);
    }

    #[test]
    fn short_wide_terminals_keep_activity_below_the_body() {
        let layout = compute(area(140, 18), 2, 10, ModalKind::None);

        assert_eq!(layout.mode, LayoutMode::Normal);
        assert_eq!(layout.activity.x, layout.menu_label.x);
        assert!(layout.activity.y > layout.menu_items.y);
        assert!(layout.activity.width > layout.menu_label.width);
    }

    #[test]
    fn clear_button_sits_on_the_activity_label_row() {
        for term in [
            area(80, 24),
            area(MIN_TERMINAL_WIDTH, MIN_TERMINAL_HEIGHT),
            area(120, 40),
            area(140, 18),
        ] {
            let layout = compute(term, 4, 10, ModalKind::None);

            assert_eq!(layout.clear_button.y, layout.activity_label.y);
            assert!(layout.clear_button.x > layout.activity_label.x);
            assert!(
                layout.clear_button.x + layout.clear_button.width
                    <= layout.activity_label.x + layout.activity_label.width
            );
        }
    }

    #[test]
    fn quit_dialog_stays_inside_the_terminal() {
        for term in [area(80, 24), area(MIN_TERMINAL_WIDTH, MIN_TERMINAL_HEIGHT)] {
            let layout = compute(term, 4, 10, ModalKind::Quit);
            let dialog = layout.dialog().expect("quit dialog");

            assert!(dialog.outer.x + dialog.outer.width <= term.width);
            assert!(dialog.outer.y + dialog.outer.height <= term.height);
            for rect in [dialog.yes, dialog.no, Some(dialog.close)].into_iter().flatten() {
                assert!(dialog.inner.contains(ratatui::layout::Position::new(rect.x, rect.y)));
                assert!(rect.x + rect.width <= dialog.inner.x + dialog.inner.width);
            }
        }
    }

    #[test]
    fn hook_selector_rows_and_hint_do_not_overlap() {
        let layout = compute(area(45, 15), 4, 10, ModalKind::HookSelector);
        let dialog = layout.dialog().expect("hook dialog");
        let list = dialog.list.expect("list");
        let hint = dialog.hint.expect("hint");

        assert!(list.y + list.height < hint.y);
        assert!(hint.y < dialog.outer.y + dialog.outer.height);
        assert!(layout.hook_list_height() > 0);
    }
}
