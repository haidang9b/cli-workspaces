//! Where everything goes on screen. Drawing and mouse hit-testing both use
//! these functions, so a click always lands on what was drawn there.

use ratatui::layout::Rect;

pub const SIDEBAR_WIDTH: u16 = 28;
/// Below this width the sidebar is hidden to leave room for the session.
const MIN_WIDTH_FOR_SIDEBAR: u16 = 70;
/// Rows above the workspace tree in the sidebar: header and the new-workspace button.
pub const SIDEBAR_HEADER_ROWS: u16 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Areas {
    pub sidebar: Option<Rect>,
    pub tabs: Rect,
    pub term: Rect,
    pub status: Rect,
}

pub fn areas(area: Rect, sidebar: bool) -> Areas {
    let main_height = area.height.saturating_sub(1);
    let status = Rect::new(area.x, area.y + main_height, area.width, area.height.min(1));
    let main = Rect::new(area.x, area.y, area.width, main_height);
    let sidebar_width = if sidebar && area.width >= MIN_WIDTH_FOR_SIDEBAR {
        SIDEBAR_WIDTH
    } else {
        0
    };
    let sidebar =
        (sidebar_width > 0).then(|| Rect::new(main.x, main.y, sidebar_width, main.height));
    let right = Rect::new(
        main.x + sidebar_width,
        main.y,
        main.width - sidebar_width,
        main.height,
    );
    let tabs = Rect::new(right.x, right.y, right.width, right.height.min(1));
    let term = Rect::new(
        right.x,
        right.y + tabs.height,
        right.width,
        right.height - tabs.height,
    );
    Areas {
        sidebar,
        tabs,
        term,
        status,
    }
}

/// The inside of the sidebar, left of its border.
pub fn sidebar_inner(sidebar: Rect) -> Rect {
    Rect::new(
        sidebar.x,
        sidebar.y,
        sidebar.width.saturating_sub(1),
        sidebar.height,
    )
}

/// The rows of the sidebar: the new-workspace button, then one row per
/// visible folder or workspace as `(row, index into the sidebar tree)`.
pub struct SidebarRows {
    pub header: Rect,
    pub button: Rect,
    pub items: Vec<(Rect, usize)>,
    /// Tree rows hidden above and below the visible window.
    pub hidden_above: usize,
    pub hidden_below: usize,
}

/// `selected` counts the button as 0 and tree rows from 1.
pub fn sidebar_rows(sidebar: Rect, count: usize, selected: usize) -> SidebarRows {
    let inner = sidebar_inner(sidebar);
    let row = |y: u16| Rect::new(inner.x, y, inner.width, 1);
    let list_top = inner.y + SIDEBAR_HEADER_ROWS.min(inner.height);
    let visible = usize::from(inner.bottom().saturating_sub(list_top));
    let first = selected
        .saturating_sub(1)
        .saturating_sub(visible.saturating_sub(1));
    let first = first.min(count.saturating_sub(visible));
    let shown = count.saturating_sub(first).min(visible);
    let items = (0..shown)
        .map(|i| (row(list_top + i as u16), first + i))
        .collect();
    SidebarRows {
        header: row(inner.y),
        button: row(inner.y + 1),
        items,
        hidden_above: first,
        hidden_below: count - first - shown,
    }
}

/// Where each tab's label goes in the tab bar, or `None` if it doesn't fit.
/// The active tab is always visible.
pub fn tab_slots(widths: &[u16], bar: Rect, active: usize) -> Vec<Option<Rect>> {
    let active = active.min(widths.len().saturating_sub(1));
    let mut first = 0;
    while first < active {
        let total: u32 = widths[first..=active].iter().map(|w| u32::from(*w)).sum();
        if total <= u32::from(bar.width) {
            break;
        }
        first += 1;
    }
    let mut slots = vec![None; widths.len()];
    let mut x = bar.x;
    for (i, width) in widths.iter().enumerate().skip(first) {
        if x + width > bar.right() {
            break;
        }
        slots[i] = Some(Rect::new(x, bar.y, *width, 1));
        x += width;
    }
    slots
}

/// A box of `width` x `height` centered in `area`, shrunk to fit.
pub fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

/// A menu popup: a border, `header` lines, the items, a blank line and a hint line.
pub struct MenuBox {
    pub outer: Rect,
    pub header: Rect,
    pub items: Rect,
    pub hint: Rect,
    /// Index of the first item shown, when the list is longer than the box.
    pub first: usize,
}

pub fn menu_box(
    area: Rect,
    width: u16,
    header_lines: u16,
    count: usize,
    selected: usize,
) -> MenuBox {
    let wanted = 2 + header_lines + count as u16 + 2;
    let outer = centered(area, width, wanted);
    let inner = Rect::new(
        outer.x + 1,
        outer.y + 1,
        outer.width.saturating_sub(2),
        outer.height.saturating_sub(2),
    );
    let header = Rect::new(
        inner.x,
        inner.y,
        inner.width,
        header_lines.min(inner.height),
    );
    let hint_y = inner.bottom().saturating_sub(1);
    let items_top = header.bottom();
    let items_height = hint_y.saturating_sub(1).saturating_sub(items_top);
    let items = Rect::new(inner.x, items_top, inner.width, items_height);
    let visible = usize::from(items.height).max(1);
    let first = selected.saturating_sub(visible - 1);
    MenuBox {
        outer,
        header,
        items,
        hint: Rect::new(inner.x, hint_y, inner.width, inner.height.min(1)),
        first,
    }
}

/// The menu item under row `y`, if any.
pub fn menu_hit(menu: &MenuBox, count: usize, x: u16, y: u16) -> Option<usize> {
    let inside =
        x >= menu.items.x && x < menu.items.right() && y >= menu.items.y && y < menu.items.bottom();
    let index = menu.first + usize::from(y.checked_sub(menu.items.y)?);
    (inside && index < count).then_some(index)
}

/// The Resume… list: the field to type in, the switch, the rows, what else
/// there is to say, and the keys.
pub struct ResumeBox {
    pub outer: Rect,
    pub field: Rect,
    pub switch: Rect,
    pub rows: Rect,
    pub note: Rect,
    pub hint: Rect,
    /// Index of the first saved session shown.
    pub first: usize,
}

/// As big as there is room for, and the same size whatever is found, so that
/// nothing moves while the user types.
pub fn resume_box(area: Rect, selected: usize) -> ResumeBox {
    let outer = centered(
        area,
        area.width.saturating_sub(4).min(110),
        area.height.saturating_sub(2).min(24),
    );
    let inner = Rect::new(
        outer.x + 1,
        outer.y + 1,
        outer.width.saturating_sub(2),
        outer.height.saturating_sub(2),
    );
    let line = |y: u16| Rect::new(inner.x, y, inner.width, 1).intersection(inner);
    let top = inner.y + 3;
    let rows = Rect::new(
        inner.x,
        top,
        inner.width,
        inner.bottom().saturating_sub(top + 2),
    )
    .intersection(inner);
    ResumeBox {
        outer,
        field: line(inner.y),
        switch: line(inner.y + 1),
        rows,
        note: line(inner.bottom().saturating_sub(2)),
        hint: line(inner.bottom().saturating_sub(1)),
        first: selected.saturating_sub(usize::from(rows.height).saturating_sub(1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_split_sidebar_tabs_terminal_and_status() {
        let a = areas(Rect::new(0, 0, 120, 40), true);
        assert_eq!(a.sidebar, Some(Rect::new(0, 0, SIDEBAR_WIDTH, 39)));
        assert_eq!(a.tabs, Rect::new(SIDEBAR_WIDTH, 0, 120 - SIDEBAR_WIDTH, 1));
        assert_eq!(a.term, Rect::new(SIDEBAR_WIDTH, 1, 120 - SIDEBAR_WIDTH, 38));
        assert_eq!(a.status, Rect::new(0, 39, 120, 1));

        let narrow = areas(Rect::new(0, 0, 50, 20), true);
        assert_eq!(narrow.sidebar, None);
        assert_eq!(narrow.term.width, 50);
    }

    #[test]
    fn tiny_screens_do_not_panic() {
        for (w, h) in [(0, 0), (1, 1), (5, 2), (80, 1)] {
            let a = areas(Rect::new(0, 0, w, h), true);
            let _ = sidebar_rows(Rect::new(0, 0, 3, h), 10, 5);
            let _ = menu_box(a.term, 40, 1, 6, 3);
            let _ = resume_box(Rect::new(0, 0, w, h), 5);
            let _ = tab_slots(&[10, 10], a.tabs, 1);
        }
    }

    #[test]
    fn sidebar_scrolls_to_keep_the_selection_visible() {
        // 10 rows: header, button, then 8 workspace rows.
        let rows = sidebar_rows(Rect::new(0, 0, 28, 10), 20, 15);
        assert_eq!(rows.items.len(), 8);
        assert!(rows.items.iter().any(|(_, i)| *i == 14));
        assert_eq!(rows.hidden_above + rows.items.len() + rows.hidden_below, 20);

        let top = sidebar_rows(Rect::new(0, 0, 28, 10), 3, 0);
        assert_eq!(
            top.items.iter().map(|(_, i)| *i).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert_eq!(top.button.y, 1);
        assert_eq!(top.items[0].0.y, 2);
    }

    #[test]
    fn active_tab_always_fits() {
        let bar = Rect::new(0, 0, 30, 1);
        let slots = tab_slots(&[12, 12, 12, 12], bar, 3);
        assert!(slots[3].is_some());
        assert!(slots[0].is_none());
        let first = tab_slots(&[12, 12, 12], bar, 0);
        assert_eq!(first[0], Some(Rect::new(0, 0, 12, 1)));
        assert_eq!(first[2], None);
    }

    #[test]
    fn menu_hits_match_rows() {
        let menu = menu_box(Rect::new(0, 0, 80, 24), 40, 1, 3, 0);
        let y = menu.items.y;
        assert_eq!(menu_hit(&menu, 3, menu.items.x, y), Some(0));
        assert_eq!(menu_hit(&menu, 3, menu.items.x, y + 2), Some(2));
        assert_eq!(menu_hit(&menu, 3, menu.items.x, y + 3), None);
        assert_eq!(menu_hit(&menu, 3, 0, y), None);
    }
}
