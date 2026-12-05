pub(crate) fn wrap(selected: usize, delta: isize, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    #[expect(clippy::cast_possible_wrap, reason = "menu sizes are bounded by the terminal")]
    let current = selected as isize + delta;
    #[expect(clippy::cast_possible_wrap, reason = "menu sizes are bounded by the terminal")]
    let count = count as isize;
    current.rem_euclid(count) as usize
}

pub(crate) fn ensure_visible(selected: usize, scroll: &mut usize, visible: usize) {
    if visible == 0 {
        return;
    }
    if selected < *scroll {
        *scroll = selected;
    } else if selected >= *scroll + visible {
        *scroll = selected.saturating_sub(visible.saturating_sub(1));
    }
}

pub(crate) fn visible_range(scroll: usize, visible: usize, count: usize) -> (usize, usize) {
    let start = scroll.min(count.saturating_sub(1));
    let end = (start + visible).min(count);
    (start, end)
}
