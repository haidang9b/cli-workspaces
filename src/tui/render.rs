//! Drawing. Reads the `App`, writes the frame; never changes state.
//!
//! The frame around the session is ours. The session area itself
//! shows the program's own screen cell by cell, exactly as it drew it.

use std::time::Instant;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Widget, Wrap};
use unicode_width::UnicodeWidthStr;

use crate::color::Rgb;
use crate::config::folder_name;
use crate::folders::{self, TreeRow};
use crate::history::{self, Page, without_codes};
use crate::state;
use crate::term::truncate;

use super::activity::Activity;
use super::app::{App, Confirm, Focus, Popup, Tab, Target, Tone};
use super::form::{Field, FormValues, Menu, TextInput, WorkspaceForm};
use super::layout::{self, MenuBox};
use super::resume::ResumeList;

const DIM: Style = Style::new().fg(Color::DarkGray);
const BAR_BG: Color = Color::Indexed(236);

pub fn draw(app: &App, frame: &mut Frame) {
    let now = Instant::now();
    let area = frame.area();
    let areas = layout::areas(area, app.sidebar_visible);
    let buf = frame.buffer_mut();
    if let Some(sidebar) = areas.sidebar {
        draw_sidebar(app, sidebar, buf);
    }
    draw_tabs(app, areas.tabs, buf, now);
    let term_cursor = draw_term(app, areas.term, buf);
    draw_status(app, areas.status, buf);
    let cursor = match app.popup {
        Some(_) => draw_popup(app, area, buf),
        None => term_cursor,
    };
    if let Some(position) = cursor {
        frame.set_cursor_position(position);
    }
}

fn rgb(color: Rgb) -> Color {
    Color::Rgb(color.0, color.1, color.2)
}

/// Black or white, whichever reads better on `color`.
fn text_on(color: Rgb) -> Color {
    let luma = 299 * u32::from(color.0) + 587 * u32::from(color.1) + 114 * u32::from(color.2);
    if luma > 140_000 {
        Color::Black
    } else {
        Color::White
    }
}

fn tone_color(tone: Tone) -> Color {
    match tone {
        Tone::Good => Color::Green,
        Tone::Warn => Color::Yellow,
        Tone::Bad => Color::Red,
        Tone::Info => Color::Cyan,
    }
}

/// Screen cells a tab's name may take; longer names end in "…".
const TAB_TITLE_MAX: usize = 36;

/// `text` cut from the left to `max` cells: "…ning\bash-workspace".
fn truncate_left(text: &str, max: usize) -> String {
    if text.width() <= max {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut start = 0;
    while start < chars.len() && chars[start..].iter().collect::<String>().width() + 1 > max {
        start += 1;
    }
    format!("…{}", chars[start..].iter().collect::<String>())
}

fn spans_width(spans: &[Span]) -> usize {
    spans.iter().map(|span| span.content.width()).sum()
}

// ----- sidebar -----

fn draw_sidebar(app: &App, area: Rect, buf: &mut Buffer) {
    let focused = app.focus == Focus::Sidebar && app.popup.is_none();
    Block::new()
        .borders(Borders::RIGHT)
        .border_style(if focused {
            Style::new().fg(Color::Cyan)
        } else {
            DIM
        })
        .render(area, buf);
    let rows = layout::sidebar_rows(area, app.tree.len(), app.selected);
    let width = usize::from(rows.header.width);

    buf.set_line(
        rows.header.x,
        rows.header.y,
        &Line::from(vec![
            Span::styled(" Workspaces", Style::new().add_modifier(Modifier::BOLD)),
            Span::styled(format!(" {}", app.recent.len()), DIM),
        ]),
        rows.header.width,
    );

    let row_style = |selected: bool| {
        if selected && focused {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        }
    };
    let marker = |selected: bool| if selected { "›" } else { " " };

    if rows.button.height > 0 && rows.button.y < area.bottom() {
        let selected = app.selected == 0;
        buf.set_style(rows.button, row_style(selected));
        buf.set_line(
            rows.button.x,
            rows.button.y,
            &Line::from(vec![
                Span::raw(marker(selected)),
                Span::styled(
                    "+ New workspace",
                    Style::new().fg(Color::Green).add_modifier(Modifier::BOLD),
                ),
            ]),
            rows.button.width,
        );
    }

    // One icon column for all rows, as wide as the widest icon shown (2-4 cells).
    let symbol = |index: &usize| match app.tree.get(*index) {
        Some(TreeRow::Workspace { name, .. }) => app
            .config
            .workspaces
            .get(name)
            .and_then(|ws| ws.symbol())
            .unwrap_or(""),
        _ => "",
    };
    let icon_col = rows
        .items
        .iter()
        .map(|(_, index)| symbol(index).width())
        .max()
        .unwrap_or(0)
        .clamp(2, 4);
    let counts = folders::counts(&app.config);
    for (row, index) in &rows.items {
        let selected = app.selected == index + 1;
        // Two cells per level, so a folder's contents line up under its name.
        let line = match app.tree.get(*index) {
            Some(TreeRow::Folder { path, depth }) => {
                let indent = 2 * depth;
                let open = !app.collapsed.contains(path);
                let count = counts.get(path).copied().unwrap_or(0).to_string();
                folder_line(
                    folder_name(path),
                    app.config.folder_rgb(path),
                    open,
                    &count,
                    indent,
                    width,
                    marker(selected),
                )
            }
            Some(TreeRow::Workspace { name, depth }) => {
                let Some(ws) = app.config.workspaces.get(name) else {
                    continue;
                };
                let indent = 2 * depth;
                let color = ws.rgb().map(rgb);
                let icon = truncate(symbol(index), icon_col);
                let icon = format!("{icon}{}", " ".repeat(icon_col - icon.width()));
                let ago = state::short_ago(app.state.last_used(name));
                let used = 1 + indent + icon_col + 1;
                let name_room = width.saturating_sub(used + ago.width() + 1);
                let shown = truncate(name, name_room);
                let gap = width.saturating_sub(used + shown.width() + ago.width());
                let name_style = color.map_or(Style::new(), |c| Style::new().fg(c));
                Line::from(vec![
                    Span::raw(marker(selected)),
                    Span::raw(" ".repeat(indent)),
                    Span::styled(icon, name_style),
                    Span::raw(" "),
                    Span::styled(shown, name_style),
                    Span::raw(" ".repeat(gap)),
                    Span::styled(ago, DIM),
                ])
            }
            None => continue,
        };
        buf.set_style(*row, row_style(selected));
        buf.set_line(row.x, row.y, &line, row.width);
    }

    if app.tree.is_empty() && rows.button.bottom() + 1 < area.bottom() {
        let hint = Paragraph::new("Save a folder you work in, then open it here.")
            .style(DIM)
            .wrap(Wrap { trim: true });
        let below = Rect::new(
            rows.button.x + 1,
            rows.button.y + 2,
            rows.button.width.saturating_sub(2),
            area.bottom().saturating_sub(rows.button.y + 2),
        );
        hint.render(below, buf);
    }
}

/// A folder row: `▾ name` (open) or `▸ name` (closed), bold in the folder's
/// color, with how many workspaces it holds at the right when there's room.
fn folder_line(
    name: &str,
    color: Option<Rgb>,
    open: bool,
    count: &str,
    indent: usize,
    width: usize,
    marker: &'static str,
) -> Line<'static> {
    let style = color.map_or(Style::new(), |c| Style::new().fg(rgb(c)));
    let used = 1 + indent + 2;
    let (shown, count) = if used + name.width() + 1 + count.width() <= width {
        (name.to_owned(), count)
    } else {
        (truncate(name, width.saturating_sub(used)), "")
    };
    let gap = width.saturating_sub(used + shown.width() + count.width());
    Line::from(vec![
        Span::raw(marker),
        Span::raw(" ".repeat(indent)),
        Span::styled(if open { "▾ " } else { "▸ " }, style),
        Span::styled(shown, style.add_modifier(Modifier::BOLD)),
        Span::raw(" ".repeat(gap)),
        Span::styled(count.to_owned(), DIM),
    ])
}

// ----- tabs -----

fn tab_spans(index: usize, tab: &Tab, active: bool, now: Instant) -> Vec<Span<'static>> {
    let color = tab.target.rgb;
    let (base, icon_style) = match (active, color) {
        (true, Some(c)) => {
            let style = Style::new()
                .bg(rgb(c))
                .fg(text_on(c))
                .add_modifier(Modifier::BOLD);
            (style, style)
        }
        (true, None) => {
            let style = Style::new()
                .bg(Color::Gray)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD);
            (style, style)
        }
        (false, c) => (
            Style::new().fg(Color::Gray),
            c.map_or(Style::new().fg(Color::Gray), |c| Style::new().fg(rgb(c))),
        ),
    };
    let mut spans = vec![Span::styled(format!(" {} ", index + 1), base)];
    if let Some(icon) = &tab.target.icon {
        spans.push(Span::styled(format!("{icon} "), icon_style));
    }
    spans.push(Span::styled(truncate(&tab.title(), TAB_TITLE_MAX), base));
    let badge = if tab.exit.is_some() {
        Some(("✕", Style::new().fg(Color::Red)))
    } else if active {
        None
    } else {
        match tab.activity(now) {
            Activity::Waiting => Some((
                "●",
                Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            )),
            Activity::Busy => Some(("…", DIM)),
            Activity::Seen => None,
        }
    };
    if let Some((mark, style)) = badge {
        spans.push(Span::styled(" ", base));
        spans.push(Span::styled(
            mark,
            if active { base.patch(style) } else { style },
        ));
    }
    spans.push(Span::styled(" ", base));
    spans.push(Span::styled("│", DIM));
    spans
}

/// Screen cells each tab label takes, in tab order.
pub fn tab_widths(app: &App, now: Instant) -> Vec<u16> {
    app.tabs
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            u16::try_from(spans_width(&tab_spans(i, tab, i == app.active, now))).unwrap_or(u16::MAX)
        })
        .collect()
}

fn draw_tabs(app: &App, area: Rect, buf: &mut Buffer, now: Instant) {
    if area.height == 0 {
        return;
    }
    if app.tabs.is_empty() {
        buf.set_line(
            area.x,
            area.y,
            &Line::from(Span::styled(" No sessions yet", DIM)),
            area.width,
        );
        return;
    }
    let widths = tab_widths(app, now);
    let slots = layout::tab_slots(&widths, area, app.active);
    let hidden = slots.iter().filter(|slot| slot.is_none()).count();
    for (i, slot) in slots.iter().enumerate() {
        if let Some(slot) = slot {
            let spans = tab_spans(i, &app.tabs[i], i == app.active, now);
            buf.set_line(slot.x, slot.y, &Line::from(spans), slot.width);
        }
    }
    if hidden > 0 && area.width > 4 {
        let text = format!(" +{hidden}");
        let x = area.right().saturating_sub(text.width() as u16);
        buf.set_string(x, area.y, text, DIM);
    }
}

// ----- the session -----

fn draw_term(app: &App, area: Rect, buf: &mut Buffer) -> Option<Position> {
    let Some(tab) = app.active_tab() else {
        draw_welcome(app, area, buf);
        return None;
    };
    let screen = tab.session.screen();
    draw_screen(screen, area, buf);

    if let Some(code) = tab.exit {
        let text = format!(
            " {} ended (exit code {code}) · r restart · x or Enter close ",
            tab.title()
        );
        let row = Rect::new(
            area.x,
            area.bottom().saturating_sub(1),
            area.width,
            area.height.min(1),
        );
        buf.set_style(row, Style::new().bg(Color::Yellow).fg(Color::Black));
        buf.set_string(
            row.x,
            row.y,
            truncate(&text, usize::from(row.width)),
            Style::new(),
        );
        return None;
    }
    if tab.scroll > 0 {
        let text = format!(" ↑ {} lines back · Esc returns to live ", tab.scroll);
        let width = (text.width() as u16).min(area.width);
        buf.set_string(
            area.right() - width,
            area.y,
            truncate(&text, usize::from(width)),
            Style::new().bg(Color::Cyan).fg(Color::Black),
        );
        return None;
    }
    if app.focus != Focus::Terminal || screen.hide_cursor() {
        return None;
    }
    let (row, col) = screen.cursor_position();
    (row < area.height && col < area.width).then(|| Position::new(area.x + col, area.y + row))
}

/// Copy a vt100 screen into the frame, cell by cell.
pub fn draw_screen(screen: &vt100::Screen, area: Rect, buf: &mut Buffer) {
    let (rows, cols) = screen.size();
    for row in 0..area.height.min(rows.get()) {
        for col in 0..area.width.min(cols.get()) {
            let Some(cell) = screen.cell(row, col) else {
                continue;
            };
            if cell.is_wide_continuation() {
                continue;
            }
            let Some(out) = buf.cell_mut(Position::new(area.x + col, area.y + row)) else {
                continue;
            };
            let mut style = Style::new()
                .fg(vt_color(cell.fgcolor()))
                .bg(vt_color(cell.bgcolor()));
            for (on, modifier) in [
                (cell.bold(), Modifier::BOLD),
                (cell.dim(), Modifier::DIM),
                (cell.italic(), Modifier::ITALIC),
                (cell.underline(), Modifier::UNDERLINED),
                (cell.inverse(), Modifier::REVERSED),
            ] {
                if on {
                    style = style.add_modifier(modifier);
                }
            }
            out.set_symbol(if cell.has_contents() {
                cell.contents()
            } else {
                " "
            });
            out.set_style(style);
        }
    }
}

fn vt_color(color: vt100::Color) -> Color {
    match color {
        vt100::Color::Default => Color::Reset,
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

fn draw_welcome(app: &App, area: Rect, buf: &mut Buffer) {
    let key = app.prefix.label();
    let first_step = if app.recent.is_empty() {
        "Press Enter on  + New workspace  to save a folder you work in."
    } else {
        "Pick a workspace on the left and press Enter to open a shell or a CLI in it."
    };
    let lines = vec![
        Line::from(Span::styled(
            "CLI Workspaces",
            Style::new().add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(first_step),
        Line::from(format!(
            "Or press {key} then n to start a session in any folder."
        )),
        Line::from(""),
        Line::from(Span::styled(
            format!("{key} then ? shows every command. Sessions are the real CLIs, untouched."),
            DIM,
        )),
    ];
    // Leave room for wrapped lines: give the text everything below its top.
    let top = area.height.saturating_sub(lines.len() as u16 + 2) / 3;
    let inner = Rect::new(
        area.x + 2,
        area.y + top,
        area.width.saturating_sub(4),
        area.height - top,
    );
    Paragraph::new(lines)
        .wrap(Wrap { trim: true })
        .render(inner, buf);
}

// ----- status bar -----

fn draw_status(app: &App, area: Rect, buf: &mut Buffer) {
    if area.height == 0 {
        return;
    }
    buf.set_style(area, Style::new().bg(BAR_BG));
    let key = app.prefix.label().to_owned();

    let right: Vec<Span> = match (&app.git_line, app.git_dir()) {
        (Some((dir, Some(line))), Some(current)) if *dir == current => vec![
            Span::styled(format!("{} ", line.repo), DIM),
            Span::styled(
                format!("{} ", line.status),
                Style::new()
                    .fg(tone_color(line.tone))
                    .add_modifier(Modifier::BOLD),
            ),
        ],
        (Some((dir, None)), Some(current)) if *dir == current => {
            vec![Span::styled("not a git repository ", DIM)]
        }
        _ => Vec::new(),
    };
    let right_width = spans_width(&right);

    let accent = |text: &str, color: Color| {
        Span::styled(
            format!(" {text} "),
            Style::new()
                .bg(color)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD),
        )
    };
    let left: Vec<Span> = if app.prefix_armed {
        vec![
            accent(&key, Color::Yellow),
            Span::raw(
                " n new · w workspaces · a add workspace · 1-9 tab · ←→ switch · x close · \
                 r restart · b sidebar · [ scroll · ? help · q quit",
            ),
        ]
    } else if let Some(note) = &app.note {
        vec![Span::styled(
            format!(" {}", note.text),
            Style::new().fg(tone_color(note.tone)),
        )]
    } else if app.scroll_mode {
        vec![
            accent("SCROLL", Color::Cyan),
            Span::raw(" ↑↓ PgUp PgDn Home End · any other key returns to live"),
        ]
    } else if app.focus == Focus::Sidebar {
        let back = if app.tabs.is_empty() {
            ""
        } else {
            " · Esc back to tab"
        };
        let folders = if app
            .tree
            .iter()
            .any(|row| matches!(row, TreeRow::Folder { .. }))
        {
            " · ←→ folders"
        } else {
            ""
        };
        vec![Span::raw(format!(
            " ↑↓ choose · Enter open{folders} · a new workspace{back} · q quit · {key} ? help"
        ))]
    } else {
        vec![Span::raw(format!(
            " {key} then: n new · w workspaces · 1-9 tab · x close · ? help"
        ))]
    };
    let left_room = usize::from(area.width).saturating_sub(right_width + 1);
    let mut x = area.x;
    let mut used = 0;
    for span in left {
        let text = truncate(&span.content, left_room.saturating_sub(used));
        used += text.width();
        let (nx, _) = buf.set_span(x, area.y, &Span::styled(text, span.style), area.width);
        x = nx;
        if used >= left_room {
            break;
        }
    }
    if right_width > 0 && right_width < usize::from(area.width) {
        let start = area.right() - right_width as u16;
        buf.set_line(start, area.y, &Line::from(right), right_width as u16);
    }
}

// ----- popups -----

fn popup_frame(buf: &mut Buffer, outer: Rect, title: Line) -> Rect {
    Clear.render(outer, buf);
    let block = Block::bordered()
        .title(title)
        .border_style(Style::new().fg(Color::Cyan));
    let inner = block.inner(outer);
    block.render(outer, buf);
    inner
}

fn menu_width<T>(menu: &Menu<T>, header: &str) -> u16 {
    let longest = menu
        .items
        .iter()
        .map(|item| 7 + item.text.width() + 2 + item.detail.width())
        .max()
        .unwrap_or(0)
        .max(header.width() + 2);
    let width = u16::try_from(longest + 2).unwrap_or(u16::MAX);
    // Wide enough for the hint line at the bottom.
    width.clamp(52, 90)
}

fn open_header(app_cwd_target: &std::path::Path) -> String {
    app_cwd_target.display().to_string()
}

const WHERE_HEADER: &str = "Start a new session in:";

pub fn open_menu_box<T>(area: Rect, menu: &Menu<T>) -> MenuBox {
    layout::menu_box(
        area,
        menu_width(menu, ""),
        1,
        menu.items.len(),
        menu.selected,
    )
}

pub fn where_menu_box<T>(area: Rect, menu: &Menu<T>) -> MenuBox {
    layout::menu_box(
        area,
        menu_width(menu, WHERE_HEADER),
        1,
        menu.items.len(),
        menu.selected,
    )
}

fn draw_menu<T>(buf: &mut Buffer, geometry: &MenuBox, title: Line, header: &str, menu: &Menu<T>) {
    let inner = popup_frame(buf, geometry.outer, title);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    buf.set_string(
        geometry.header.x + 1,
        geometry.header.y,
        truncate_left(header, usize::from(geometry.header.width.saturating_sub(2))),
        DIM,
    );
    let width = usize::from(geometry.items.width);
    for (offset, item) in menu.items.iter().enumerate().skip(geometry.first) {
        let y = geometry.items.y + (offset - geometry.first) as u16;
        if y >= geometry.items.bottom() {
            break;
        }
        let selected = offset == menu.selected;
        let row = Rect::new(geometry.items.x, y, geometry.items.width, 1);
        let text_style = if item.enabled { Style::new() } else { DIM };
        if selected {
            buf.set_style(row, Style::new().add_modifier(Modifier::REVERSED));
        }
        let number = if offset < 9 {
            format!(" {} ", offset + 1)
        } else {
            "   ".to_owned()
        };
        let mut spans = vec![Span::styled(number, DIM)];
        match &item.icon {
            Some((icon, color)) => spans.push(Span::styled(
                format!("{icon} "),
                color.map_or(Style::new(), |c| Style::new().fg(rgb(c))),
            )),
            None => spans.push(Span::raw("")),
        }
        spans.push(Span::styled(item.text.clone(), text_style));
        let used = spans_width(&spans) + 2;
        if !item.detail.is_empty() && width > used + 4 {
            spans.push(Span::raw("  "));
            let cut = if item.detail_from_start {
                truncate
            } else {
                truncate_left
            };
            spans.push(Span::styled(cut(&item.detail, width - used - 1), DIM));
        }
        buf.set_line(row.x, row.y, &Line::from(spans), row.width);
    }
    // On the empty line above the keys.
    let shown = geometry.first + usize::from(geometry.items.height);
    let below = menu.items.len().saturating_sub(shown);
    if below > 0 && geometry.items.bottom() < geometry.hint.y {
        let text = truncate(&format!(" ↓ {below} more"), width);
        buf.set_string(geometry.items.x, geometry.items.bottom(), text, DIM);
    }
    buf.set_string(
        geometry.hint.x + 1,
        geometry.hint.y,
        truncate(
            "↑↓ choose · Enter open · 1-9 pick · Esc cancel",
            usize::from(geometry.hint.width.saturating_sub(1)),
        ),
        DIM,
    );
}

/// The title of a popup about `target`: "Open in ★ api".
fn target_title(before: &'static str, target: &Target) -> Line<'static> {
    let mut title = vec![Span::raw(before)];
    if let Some(icon) = &target.icon {
        title.push(Span::styled(
            format!("{icon} "),
            target.rgb.map_or(Style::new(), |c| Style::new().fg(rgb(c))),
        ));
    }
    title.push(Span::styled(
        format!("{} ", target.name),
        Style::new().add_modifier(Modifier::BOLD),
    ));
    Line::from(title)
}

fn draw_popup(app: &App, area: Rect, buf: &mut Buffer) -> Option<Position> {
    match app.popup.as_ref()? {
        Popup::Open { target, menu } => {
            let geometry = open_menu_box(area, menu);
            draw_menu(
                buf,
                &geometry,
                target_title(" Open in ", target),
                &open_header(&target.dir),
                menu,
            );
            None
        }
        Popup::Where(menu) => {
            let geometry = where_menu_box(area, menu);
            draw_menu(
                buf,
                &geometry,
                Line::from(" New session "),
                WHERE_HEADER,
                menu,
            );
            None
        }
        Popup::Resume(list) => draw_resume(list, area, buf),
        Popup::Message(text) => {
            let keys = Line::from(Span::styled("Enter or Esc close", DIM));
            draw_text(" Resume ", text, keys, area, buf);
            None
        }
        Popup::Confirm(Confirm::Resume { found, .. }) => {
            let title = truncate(&found.session.title(), QUESTION_TITLE_MAX);
            let question = history::may_be_running_question(&title);
            draw_text(" Resume ", &question, yes_or_no(), area, buf);
            None
        }
        Popup::NewWorkspace(form) => draw_form(form, area, buf),
        Popup::Rename { id, input, .. } => {
            let tab = app.tabs.iter().find(|tab| tab.id == *id);
            draw_rename(tab, input, area, buf)
        }
        Popup::Confirm(confirm) => {
            let (title, text) = match confirm {
                Confirm::Quit => {
                    let running = app.tabs.iter().filter(|tab| tab.exit.is_none()).count();
                    (
                        " Quit CLI Workspaces ",
                        format!(
                            "{running} session{} still running. End {} and quit?",
                            if running == 1 { " is" } else { "s are" },
                            if running == 1 { "it" } else { "them" }
                        ),
                    )
                }
                Confirm::CloseTab(id) => {
                    let name = app
                        .tabs
                        .iter()
                        .find(|tab| tab.id == *id)
                        .map_or_else(String::new, Tab::title);
                    (" Close tab ", format!("{name} is still running. End it?"))
                }
                Confirm::Resume { .. } => return None, // drawn above
            };
            let outer = layout::centered(area, 52, 6);
            let inner = popup_frame(buf, outer, Line::from(title));
            Paragraph::new(vec![Line::from(text), Line::from(""), yes_or_no()])
                .wrap(Wrap { trim: true })
                .render(inner.inner(ratatui::layout::Margin::new(1, 0)), buf);
            None
        }
        Popup::Help => {
            let lines = help_lines(app.prefix.label());
            let outer = layout::centered(area, 66, lines.len() as u16 + 2);
            let inner = popup_frame(buf, outer, Line::from(" Keys "));
            Paragraph::new(lines).render(inner, buf);
            None
        }
    }
}

fn yes_or_no() -> Line<'static> {
    let key = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);
    Line::from(vec![
        Span::styled("y", key),
        Span::raw(" yes   "),
        Span::styled("n", key),
        Span::raw(" no"),
    ])
}

/// A box around a text of any length, with `keys` below it.
fn draw_text(title: &'static str, text: &str, keys: Line, area: Rect, buf: &mut Buffer) {
    let room = usize::from(area.width.saturating_sub(4)).clamp(1, 90);
    let lines = wrapped(text, room);
    let width = lines.iter().map(|line| line.width()).max().unwrap_or(0);
    let width = u16::try_from(width.max(keys.width())).unwrap_or(u16::MAX);
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX);
    let outer = layout::centered(area, width.saturating_add(4), height.saturating_add(4));
    let inner = popup_frame(buf, outer, Line::from(title));
    if inner.width < 3 || inner.height == 0 {
        return;
    }
    let last = inner.bottom() - 1;
    for (y, line) in (inner.y..last).zip(&lines) {
        buf.set_string(inner.x + 1, y, line, Style::new());
    }
    buf.set_line(inner.x + 1, last, &keys, inner.width - 2);
}

/// `text` in lines of at most `width` cells, cut between words where it can be.
/// A line keeps the spaces it starts with.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut now = String::new();
        for word in without_codes(line).split_inclusive(' ') {
            if !now.trim().is_empty() && now.width() + word.trim_end().width() > width {
                lines.push(std::mem::take(&mut now));
            }
            for c in word.chars() {
                if now.width() + c.to_string().width() > width {
                    if c == ' ' {
                        continue; // the next word starts a line anyway
                    }
                    lines.push(std::mem::take(&mut now));
                }
                now.push(c);
            }
        }
        lines.push(now);
    }
    lines
        .iter()
        .map(|line| line.trim_end().to_owned())
        .collect()
}

pub fn help_lines(key: &str) -> Vec<Line<'static>> {
    let bold = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);
    let row = |keys: &str, what: &str| {
        Line::from(vec![
            Span::styled(format!("  {keys:<9}"), bold),
            Span::raw(what.to_owned()),
        ])
    };
    vec![
        Line::from(Span::styled(
            format!(" Press {key}, then:"),
            Style::new().add_modifier(Modifier::BOLD),
        )),
        row("n", "new session: pick a folder, then a shell or a CLI"),
        row("w", "go to the workspace list"),
        row("a", "new workspace"),
        row("1-9", "go to tab 1-9"),
        row("← →", "previous / next tab"),
        row("x", "close the tab"),
        row(",", "rename the tab (empty: name it after its program)"),
        row("r", "restart a tab whose program ended"),
        row("b", "show / hide the workspace list"),
        row("[", "scroll back through history (Esc returns)"),
        row("?", "this help"),
        row("q", "quit"),
        row(key, &format!("send {key} to the program")),
        Line::from(""),
        Line::from(Span::styled(
            " Workspace list: ↑↓ choose · Enter open · a new · Esc back",
            DIM,
        )),
        Line::from(Span::styled(
            " Folders: Enter or click opens/closes · → open/in · ← close/up",
            DIM,
        )),
        Line::from(Span::styled(
            " Mouse: click workspaces, tabs and menus · wheel scrolls history",
            DIM,
        )),
        Line::from(Span::styled(
            " Every other key goes straight to the program in the tab.",
            DIM,
        )),
    ]
}

/// The rename box: the name being typed, what the tab runs, and the keys.
fn draw_rename(
    tab: Option<&Tab>,
    input: &TextInput,
    area: Rect,
    buf: &mut Buffer,
) -> Option<Position> {
    let outer = layout::centered(area, 60, 6);
    let inner = popup_frame(buf, outer, Line::from(" Rename tab "));
    if inner.width < 8 || inner.height < 3 {
        return None;
    }
    let room = usize::from(inner.width.saturating_sub(2));
    let field = Rect::new(inner.x, inner.y, inner.width, 1);
    let cursor = draw_field(input, "automatic name", field, buf);
    if let Some(tab) = tab {
        let mut about = tab.started();
        let program = tab.program();
        if !program.is_empty() {
            about.push_str(" · ");
            about.push_str(&program);
        }
        buf.set_string(inner.x + 1, inner.y + 1, truncate(&about, room), DIM);
    }
    buf.set_string(
        inner.x + 1,
        inner.bottom() - 1,
        truncate("Enter keep · Esc cancel · empty: automatic name", room),
        DIM,
    );
    Some(cursor)
}

/// A line to type in, with `hint` while it's empty. Returns where the cursor is.
fn draw_field(input: &TextInput, hint: &str, field: Rect, buf: &mut Buffer) -> Position {
    let room = usize::from(field.width.saturating_sub(2));
    let value = input.value();
    // Keep the end (and the cursor) in view when the text is longer than the field.
    let (shown, dropped) = if value.width() <= room {
        (value.to_owned(), 0)
    } else {
        let shown = truncate_left(value, room);
        (shown.clone(), value.width() + 1 - shown.width())
    };
    buf.set_style(field, Style::new().add_modifier(Modifier::UNDERLINED));
    buf.set_string(field.x + 1, field.y, &shown, Style::new());
    if value.is_empty() {
        buf.set_string(field.x + 1, field.y, truncate(hint, room), DIM);
    }
    let x = if dropped > 0 {
        (input.cursor_width() + 1).saturating_sub(dropped)
    } else {
        input.cursor_width()
    };
    Position::new(
        (field.x + 1 + x as u16).min(field.right().saturating_sub(1)),
        field.y,
    )
}

/// Screen cells of a title in the question whether to resume it.
const QUESTION_TITLE_MAX: usize = 60;

fn draw_resume(list: &ResumeList, area: Rect, buf: &mut Buffer) -> Option<Position> {
    let geometry = layout::resume_box(area, list.selected);
    let title = target_title(" Resume in ", &list.target);
    let inner = popup_frame(buf, geometry.outer, title);
    if inner.width < 12 || inner.height < 3 {
        return None;
    }
    let room = usize::from(inner.width.saturating_sub(2));
    let text = |buf: &mut Buffer, line: Rect, text: &str, style: Style| {
        if !line.is_empty() {
            buf.set_string(line.x + 1, line.y, truncate(text, room), style);
        }
    };
    let hint = "a word of the title, the first prompt or the path";
    let cursor = draw_field(&list.input, hint, geometry.field, buf);
    let mark = if list.everywhere { "x" } else { " " };
    let name = &list.target.name;
    let switch = format!("[{mark}] Tab: every folder on disk, not only {name}");
    text(buf, geometry.switch, &switch, Style::new());

    let first_row = Rect {
        height: geometry.rows.height.min(1),
        ..geometry.rows
    };
    match &list.page {
        None => text(buf, first_row, "Reading the saved sessions…", DIM),
        Some(page) if page.items.is_empty() => {
            let place = if list.everywhere {
                String::new()
            } else {
                format!(" in {name}")
            };
            let none = if list.input.value().trim().is_empty() {
                format!("No saved sessions{place}.")
            } else {
                format!("No saved session{place} has those words.")
            };
            text(buf, first_row, &none, DIM);
        }
        Some(page) => draw_saved_sessions(page, list.selected, geometry.first, geometry.rows, buf),
    }
    let more = list.page.as_ref().map_or(0, |page| page.more);
    if list.checking {
        text(buf, geometry.note, "Looking at it…", DIM);
    } else if more > 0 {
        text(
            buf,
            geometry.note,
            &format!("{more} more. Type to find them."),
            DIM,
        );
    }
    let keys = "↑↓ choose · Enter resume · Tab every folder on disk · Esc cancel";
    text(buf, geometry.hint, keys, DIM);
    Some(cursor)
}

/// Screen cells of what a saved session is marked with, such as `claude:work`.
const LABEL_MAX: usize = 24;

/// A line for each: its CLI, how long ago it was used, its title and its directory.
fn draw_saved_sessions(page: &Page, selected: usize, first: usize, rows: Rect, buf: &mut Buffer) {
    // As wide as the widest in the whole list, so that scrolling moves nothing.
    let widest = |cell: fn(&history::Item) -> &str| {
        let widths = page.items.iter().map(|item| cell(item).width());
        widths.max().unwrap_or(0)
    };
    let label_width = widest(|item| &item.label).min(LABEL_MAX);
    let used_width = widest(|item| &item.used);
    let left = usize::from(rows.width).saturating_sub(1 + label_width + 2 + used_width + 2 + 1);
    // The title comes first: a directory gets what is over, up to two fifths.
    let dir_width = if left < 30 {
        0
    } else {
        widest(|item| &item.dir).min(left * 2 / 5)
    };
    let title_width = left.saturating_sub(dir_width + 2);
    for (y, (index, item)) in (rows.y..rows.bottom()).zip(page.items.iter().enumerate().skip(first))
    {
        let label = truncate(&item.label, label_width);
        let title = truncate(&item.title, title_width);
        let (label_gap, title_gap) = (label_width - label.width(), title_width - title.width());
        let dir = if dir_width == 0 {
            String::new()
        } else {
            truncate_left(&item.dir, dir_width)
        };
        let line = Line::from(vec![
            Span::styled(format!(" {label}{}  ", " ".repeat(label_gap)), DIM),
            Span::styled(format!("{:>used_width$}  ", item.used), DIM),
            Span::raw(format!("{title}{}  ", " ".repeat(title_gap))),
            Span::styled(dir, DIM),
        ]);
        if index == selected {
            let row = Rect::new(rows.x, y, rows.width, 1);
            buf.set_style(row, Style::new().add_modifier(Modifier::REVERSED));
        }
        buf.set_line(rows.x, y, &line, rows.width);
    }
}

fn draw_form(form: &WorkspaceForm, area: Rect, buf: &mut Buffer) -> Option<Position> {
    let outer = layout::centered(area, 68, 14);
    let inner = popup_frame(buf, outer, Line::from(" New workspace "));
    if inner.width < 12 || inner.height < 4 {
        return None;
    }
    let label_width = 9u16;
    let value_x = inner.x + 1 + label_width;
    let value_room = usize::from(inner.right().saturating_sub(value_x + 1));
    let mut cursor = None;

    for (i, field) in Field::ALL.iter().enumerate() {
        let y = inner.y + i as u16;
        if y >= inner.bottom() {
            break;
        }
        let focused = form.field == *field;
        let label_style = if focused {
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        buf.set_string(inner.x + 1, y, field.label(), label_style);
        let input = form.input(*field);
        let empty = input.value().is_empty();
        let hint = match field {
            Field::Icon | Field::Color | Field::Folder if focused && form.browses() => {
                "  ←/→ browse"
            }
            Field::Icon | Field::Color if empty => "(none)",
            Field::Folder if empty => "(top level)",
            _ => "",
        };
        let hint_room = if input.value().is_empty() {
            0
        } else {
            hint.width()
        };
        let room = value_room.saturating_sub(hint_room);
        let value = input.value();
        let (shown, dropped) = if value.width() <= room {
            (value.to_owned(), 0)
        } else {
            let shown = truncate_left(value, room);
            let dropped = value.width() + 1 - shown.width();
            (shown, dropped)
        };
        buf.set_string(value_x, y, &shown, Style::new());
        let after = value_x + shown.width() as u16;
        let swatch = match field {
            Field::Color => crate::color::parse(value).ok(),
            _ => None,
        };
        let mut hint_x = after;
        if let Some(color) = swatch {
            buf.set_string(after + 1, y, "■■", Style::new().fg(rgb(color)));
            hint_x += 3;
        }
        buf.set_string(hint_x, y, hint, DIM);
        if focused {
            // With the start cut off, "…" takes one cell and `dropped` cells are hidden.
            let x = if dropped > 0 {
                (input.cursor_width() + 1).saturating_sub(dropped)
            } else {
                input.cursor_width()
            };
            cursor = Some(Position::new(
                (value_x + x as u16).min(inner.right() - 1),
                y,
            ));
        }
    }

    let FormValues { name, folder, .. } = form.values();
    let (icon, color) = form.preview();
    let style = color.map_or(Style::new(), |c| Style::new().fg(rgb(c)));
    let preview_y = inner.y + Field::ALL.len() as u16 + 1;
    if preview_y < inner.bottom() {
        let mut spans = vec![Span::raw(format!(
            " {:<width$}",
            "Preview",
            width = usize::from(label_width)
        ))];
        if let Some(icon) = icon {
            spans.push(Span::styled(format!("{icon} "), style));
        }
        spans.push(Span::styled(
            if name.is_empty() {
                "name".to_owned()
            } else {
                name
            },
            style.add_modifier(Modifier::BOLD),
        ));
        if let Some(folder) = folder {
            spans.push(Span::styled(format!("  in {folder}/"), DIM));
        }
        buf.set_line(inner.x, preview_y, &Line::from(spans), inner.width);
    }
    if let Some(error) = &form.error {
        let error_top = preview_y + 2 - inner.y;
        let error_area = Rect::new(
            inner.x + 1,
            inner.y + error_top,
            inner.width.saturating_sub(2),
            inner.height.saturating_sub(error_top + 2).max(1),
        )
        .intersection(inner);
        Paragraph::new(error.as_str())
            .style(Style::new().fg(Color::Red))
            .wrap(Wrap { trim: true })
            .render(error_area, buf);
    }
    buf.set_string(
        inner.x + 1,
        inner.bottom() - 1,
        truncate(
            "Enter save · Tab/↑↓ next field · Esc cancel · Ctrl+U clear",
            usize::from(inner.width.saturating_sub(2)),
        ),
        DIM,
    );
    cursor
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::launcher::Launch;
    use crate::paths::Paths;
    use crate::pty::Session;
    use crate::tui::app::Msg;
    use crate::workspaces::{self, WorkspaceOptions};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use std::path::Path;
    use std::sync::mpsc;

    fn app(names: &[(&str, &str, &str)]) -> (tempfile::TempDir, App) {
        let items: Vec<_> = names
            .iter()
            .map(|(name, icon, color)| (*name, *icon, *color, None))
            .collect();
        app_in_folders(&items)
    }

    /// Workspaces with icon, color and tree folder.
    fn app_in_folders(items: &[(&str, &str, &str, Option<&str>)]) -> (tempfile::TempDir, App) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        for (name, icon, color, folder) in items {
            let dir = tmp.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            workspaces::create(
                &paths,
                name,
                WorkspaceOptions {
                    dir: Some(dir),
                    folder: folder.map(str::to_owned),
                    icon: Some((*icon).into()),
                    color: Some((*color).into()),
                    ..WorkspaceOptions::default()
                },
            )
            .unwrap();
        }
        // `create` records "used" in whole seconds, so a second ticking over
        // between two creates would reorder the list. Same time for all: by name.
        let mut used = state::State::load(&paths.state_file());
        let at = state::now();
        for (name, ..) in items {
            used.touch_workspace(name, at);
        }
        used.save(&paths.state_file()).unwrap();
        let config = Config::load(&paths.config_file()).unwrap();
        let (tx, _rx) = mpsc::channel::<Msg>();
        (tmp, App::new(paths, config, tx, (90, 16)))
    }

    fn draw_buffer(app: &App) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(app.size.0, app.size.1)).unwrap();
        terminal.draw(|frame| draw(app, frame)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn render(app: &App) -> String {
        // Cells only, one line per row: styles are checked by the unit tests.
        let buffer = draw_buffer(app);
        (0..buffer.area.height)
            .map(|y| {
                let mut line = String::new();
                let mut skip = 0;
                for x in 0..buffer.area.width {
                    if skip > 0 {
                        skip -= 1;
                        continue;
                    }
                    let symbol = buffer[(x, y)].symbol();
                    skip = symbol.width().saturating_sub(1);
                    line.push_str(symbol);
                }
                line.trim_end().to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn home_screen() {
        let (_tmp, app) = app(&[("api", "star", "blue"), ("docs", "pencil", "green")]);
        insta::assert_snapshot!(render(&app));
    }

    #[test]
    fn home_screen_with_folders() {
        let (tmp, mut app) = app_in_folders(&[
            ("api", "star", "blue", Some("work")),
            ("acme", "flag", "pink", Some("work/clients")),
            ("notes", "pencil", "green", Some("learning")),
            (
                "a-workspace-with-a-long-name",
                "code",
                "teal",
                Some("work/clients"),
            ),
            ("docs", "term", "purple", None),
        ]);
        crate::folders::set_color(&Paths::under(tmp.path()), "work", Some("orange".into()))
            .unwrap();
        app.config = Config::load(&Paths::under(tmp.path()).config_file()).unwrap();
        // Close `learning` (the first row) the way a user does: Enter on it.
        app.selected = 1;
        app.on_key(
            crossterm::event::KeyEvent::from(crossterm::event::KeyCode::Enter),
            Instant::now(),
        );
        assert!(app.collapsed.contains("learning"));
        // Then select `api`.
        app.selected = 1 + app
            .tree
            .iter()
            .position(|row| matches!(row, TreeRow::Workspace { name, .. } if name == "api"))
            .unwrap();
        insta::assert_snapshot!(render(&app));

        // Folder names are bold in the folder's color, inherited by `clients`.
        let buffer = draw_buffer(&app);
        let orange = crate::color::parse("orange").unwrap();
        // The first cell of the name after a folder row's arrow.
        let name_cell = |row: &str| {
            (0..buffer.area.height)
                .find_map(|y| {
                    let line: String = (0..layout::SIDEBAR_WIDTH)
                        .map(|x| buffer[(x, y)].symbol())
                        .collect();
                    let at = line.find(row)?;
                    Some((line[..at].chars().count() as u16 + 2, y))
                })
                .unwrap()
        };
        for row in ["▾ work", "▾ clients"] {
            let cell = &buffer[name_cell(row)];
            assert_eq!(cell.fg, rgb(orange), "{row}");
            assert!(cell.modifier.contains(Modifier::BOLD), "{row}");
        }
        let learning = &buffer[name_cell("▸ learning")];
        assert_eq!(learning.fg, Color::Reset, "no color of its own or above");
        assert!(learning.modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn empty_home_screen() {
        let (_tmp, app) = app(&[]);
        insta::assert_snapshot!(render(&app));
    }

    #[test]
    fn a_session_tab_with_a_waiting_background_tab() {
        let (_tmp, mut app) = app(&[("api", "star", "blue"), ("docs", "pencil", "green")]);
        let now = Instant::now();
        let earlier = now - std::time::Duration::from_secs(20);
        for (id, name) in [(1, "docs"), (2, "api")] {
            let target = app.workspace_target(name).unwrap();
            let session = Session::detached(app.term_size());
            app.add_tab(id, target, Launch::Shell, session, earlier);
        }
        // Output in the background tab after it was last seen, and long
        // enough ago that the tab now counts as waiting.
        app.handle(
            Msg::Output(1, b"done".to_vec()),
            now - std::time::Duration::from_secs(10),
        );
        app.handle(
            Msg::Output(2, b"C:\\work\\api> \x1b[1mbold\x1b[0m".to_vec()),
            now,
        );
        insta::assert_snapshot!(render(&app));
    }

    #[test]
    fn tabs_show_program_titles_and_names() {
        let (_tmp, mut app) = app(&[("api", "star", "blue")]);
        app.size = (130, 14);
        let now = Instant::now();
        for (id, launch) in [(1, Launch::Shell), (2, Launch::Shell), (3, Launch::Shell)] {
            let target = app.workspace_target("api").unwrap();
            let session = Session::detached(app.term_size());
            app.add_tab(id, target, launch, session, now);
        }
        // cmd says what it runs; a long title is cut; the last tab has a name.
        app.handle(
            Msg::Output(
                1,
                b"\x1b]0;C:\\WINDOWS\\system32\\cmd.exe - npm  run dev\x07".to_vec(),
            ),
            now,
        );
        app.handle(
            Msg::Output(
                2,
                "\x1b]0;\u{2733} Fix the flaky login test in the API\x07"
                    .as_bytes()
                    .to_vec(),
            ),
            now,
        );
        app.tabs[2].name = Some("tests".into());
        let text = render(&app);
        let bar = text.lines().next().unwrap();
        assert!(bar.contains("api: cmd - npm run dev"), "{bar}");
        assert!(
            bar.contains("api: ✳ Fix the flaky login test in …"),
            "{bar}"
        );
        assert!(bar.contains("★ tests"), "{bar}");

        app.popup = Some(Popup::Rename {
            id: 1,
            input: TextInput::new("dev server"),
            initial: "api: cmd - npm run dev".into(),
        });
        insta::assert_snapshot!(render(&app));
    }

    #[test]
    fn new_workspace_form() {
        let (_tmp, mut app) = app(&[]);
        let mut form = WorkspaceForm::new(Path::new("/work/shop"));
        form.name.set("shop");
        form.icon.set("rocket-ish");
        form.color.set("purple");
        form.folder.set("work/clients");
        form.error = Some("workspace name \"shop!\" is invalid".into());
        app.popup = Some(Popup::NewWorkspace(form));
        insta::assert_snapshot!(render(&app));
    }

    /// A workspace whose directory is the same on every computer.
    fn shop() -> Target {
        Target {
            workspace: Some("shop".into()),
            dir: "/code/shop".into(),
            name: "shop".into(),
            icon: Some("★".into()),
            rgb: None,
        }
    }

    fn popup(size: (u16, u16), popup: Popup) -> (tempfile::TempDir, App) {
        let (tmp, mut app) = app(&[]);
        app.size = size;
        app.popup = Some(popup);
        (tmp, app)
    }

    #[test]
    fn a_workspaces_menu() {
        let (_tmp, mut app) = app(&[]);
        app.popup = Some(app.open_menu(shop()));
        // The shell of the computer that runs the test.
        if let Some(Popup::Open { menu, .. }) = &mut app.popup {
            menu.items[0].detail = "a-shell".into();
        }
        insta::assert_snapshot!(render(&app));
    }

    /// The menu of a workspace with `commands`, on a computer with three CLIs.
    fn menu_with(
        size: (u16, u16),
        commands: impl IntoIterator<Item = (String, String)>,
    ) -> (tempfile::TempDir, App) {
        let (tmp, mut app) = app(&[]);
        app.size = size;
        for (i, (_, installed)) in app.tools.iter_mut().enumerate() {
            *installed = i < 3;
        }
        let mut shop_in_config = crate::config::Workspace::new("/code/shop".into());
        shop_in_config.commands.extend(commands);
        app.config.workspaces.insert("shop".into(), shop_in_config);
        app.popup = Some(app.open_menu(shop()));
        // The shell of the computer that runs the test.
        if let Some(Popup::Open { menu, .. }) = &mut app.popup {
            menu.items[0].detail = "a-shell".into();
        }
        (tmp, app)
    }

    fn ten_commands() -> impl Iterator<Item = (String, String)> {
        (0..10).map(|i| (format!("task-{i}"), format!("npm run task-{i}")))
    }

    #[test]
    fn a_menu_with_ten_commands_fits_24_rows() {
        let long = "docker compose --file docker-compose.dev.yml up --build --remove-orphans";
        let commands = ten_commands().chain([("task-3".to_owned(), long.to_owned())]);
        let (_tmp, app) = menu_with((80, 24), commands);
        insta::assert_snapshot!(render(&app));
    }

    #[test]
    fn a_menu_that_is_too_long_says_so_and_shows_what_is_chosen() {
        let (_tmp, mut app) = menu_with((80, 16), ten_commands());
        assert!(render(&app).contains("↓ 5 more"), "{}", render(&app));
        let mut seen = Vec::new();
        loop {
            let Some(Popup::Open { menu, .. }) = &mut app.popup else {
                unreachable!("nothing closes it");
            };
            let chosen = menu.items[menu.selected].text.clone();
            menu.step(1);
            if seen.contains(&chosen) {
                break;
            }
            seen.push(chosen);
        }
        // Around once: the last one is Resume…, and nothing is below it.
        assert_eq!(seen.len(), 15, "all but the CLI that isn't installed");
        for text in seen {
            if let Some(Popup::Open { menu, .. }) = &mut app.popup {
                menu.selected = menu.items.iter().position(|i| i.text == text).unwrap();
            }
            let shown = render(&app);
            assert!(shown.contains(&format!(" {text}  ")), "{text}: {shown}");
            assert_eq!(shown.contains("more"), text != "Resume…", "{shown}");
        }
    }

    #[test]
    fn a_command_of_any_length_shows_its_start_in_a_menu_as_wide_as_can_be() {
        for length in [200, 65_530] {
            let line = format!("npm run dev {}", "x".repeat(length));
            let (_tmp, app) = menu_with((120, 24), [("dev".to_owned(), line)]);
            let shown = render(&app);
            let row = shown.lines().find(|row| row.contains(" dev  ")).unwrap();
            let (_, row) = row.split_once("6 dev  ").expect("it's the sixth");
            assert!(row.starts_with("npm run dev xxx"), "{shown}");
            assert!(row.contains("x… │"), "{shown}");
            assert!(row.width() > 70, "{shown}");
        }
    }

    fn saved(label: &str, used: &str, title: &str, dir: &str) -> history::Item {
        history::Item {
            tool: crate::adapters::ToolId::Claude,
            label: label.into(),
            id: "7d1f".into(),
            title: title.into(),
            dir: dir.into(),
            used: used.into(),
        }
    }

    fn resume_list(app: &App) -> ResumeList {
        ResumeList::open(1, app.paths.clone(), shop(), |_| {}).unwrap()
    }

    #[test]
    fn the_list_of_saved_sessions() {
        let (_tmp, mut app) = app(&[]);
        app.size = (110, 16);
        let mut list = resume_list(&app);
        list.input.set("the");
        list.selected = 1;
        list.page = Some(Page {
            items: vec![
                saved("claude", "5m", "Fix the login test", "/code/shop"),
                saved(
                    "claude:work",
                    "3h",
                    "Sửa trang Đà Nẵng 🚀 for the summer sale, with the pictures of last year and a map",
                    "/code/shop/api",
                ),
                saved(
                    "gemini",
                    "12d",
                    "why is the start page so slow?",
                    "/code/shop/a/directory/that/is/far/too/deep/to/show/all/of/it",
                ),
            ],
            more: 12,
        });
        app.popup = Some(Popup::Resume(list));
        insta::assert_snapshot!(render(&app));
    }

    #[test]
    fn the_list_says_that_it_reads_that_there_is_nothing_and_that_it_looks() {
        let (_tmp, mut app) = app(&[]);
        let says = |app: &mut App, change: &dyn Fn(&mut ResumeList), what: &str| {
            let mut list = resume_list(app);
            change(&mut list);
            app.popup = Some(Popup::Resume(list));
            let text = render(app);
            assert!(text.contains(what), "{what}\n{text}");
        };
        let nothing = || {
            Some(Page {
                items: Vec::new(),
                more: 0,
            })
        };
        says(&mut app, &|_| {}, "Reading the saved sessions…");
        says(
            &mut app,
            &|list| list.page = nothing(),
            "No saved sessions in shop.",
        );
        says(
            &mut app,
            &|list| {
                list.page = nothing();
                list.input.set("login");
            },
            "No saved session in shop has those words.",
        );
        says(
            &mut app,
            &|list| {
                list.page = nothing();
                list.everywhere = true;
            },
            "No saved sessions.",
        );
        says(
            &mut app,
            &|list| list.everywhere = true,
            "[x] Tab: every folder on disk",
        );
        says(&mut app, &|list| list.checking = true, "Looking at it…");
    }

    #[test]
    fn a_saved_session_that_may_be_running_is_a_question() {
        let session = history::SavedSession {
            tool: crate::adapters::ToolId::Claude,
            id: "7d1f".into(),
            name: Some(format!(
                "Fix the login \u{1b}[2Jtest {}",
                "again and ".repeat(9)
            )),
            prompt: None,
            dir: None,
            used: 0,
            changed: 0,
            starts: Vec::new(),
        };
        let found = Box::new(history::Resumable {
            session,
            launch: Launch::Shell,
            dir: "/code/shop".into(),
            may_be_running: true,
        });
        let question = Popup::Confirm(Confirm::Resume {
            target: shop(),
            found,
        });
        let (_tmp, app) = popup((90, 16), question);
        insta::assert_snapshot!(render(&app));
    }

    #[test]
    fn several_ways_to_resume_are_shown_whole() {
        let text = "2 of your ways to start Claude Code share the config folder this saved session is in: \
                    claude:home, claude:work. CLI Workspaces doesn't choose between them for you. Go to \
                    /code/shop\u{1b}[2J and run the one you mean:\n\
                    \n  cliws run claude -p home -- --resume 0a000000-0000-4000-8000-000000000001\
                    \n  cliws run claude -p work -- --resume 0a000000-0000-4000-8000-000000000001";
        // On 80 columns too, so that a command can be copied from one line.
        let (_tmp, app) = popup((80, 16), Popup::Message(text.into()));
        insta::assert_snapshot!(render(&app));
    }

    #[test]
    fn a_long_text_is_cut_between_words() {
        let lines = |text| wrapped(text, 7);
        assert_eq!(lines("one two three"), ["one two", "three"]);
        assert_eq!(lines("one\n\n  two of"), ["one", "", "  two", "of"]);
        assert_eq!(lines("a C:/code/shop"), ["a", "C:/code", "/shop"]);
    }

    #[test]
    fn popups_about_saved_sessions_fit_any_terminal() {
        let (_tmp, mut app) = app(&[]);
        let long = "a/path/without/spaces/".repeat(20);
        for size in [(1, 1), (5, 3), (20, 5), (24, 8), (40, 10), (200, 60)] {
            app.size = size;
            let mut list = resume_list(&app);
            list.input.set(&long);
            list.selected = 29;
            list.page = Some(Page {
                items: vec![saved("claude:home, claude:work", "300d", &long, &long); 30],
                more: 1,
            });
            for popup in [Popup::Resume(list), Popup::Message(long.clone())] {
                app.popup = Some(popup);
                render(&app);
            }
        }
    }

    #[test]
    fn help_popup_fits() {
        let (_tmp, mut app) = app(&[]);
        app.size = (90, 24);
        app.popup = Some(Popup::Help);
        let text = render(&app);
        assert!(text.contains("new session"));
        assert!(text.contains("send Ctrl+] to the program"));
        assert!(
            text.contains("Folders: Enter or click opens/closes"),
            "{text}"
        );
    }

    #[test]
    fn wide_icons_are_not_cut() {
        let (_tmp, app) = app(&[("cliws", "code", "teal"), ("lab", "🧪", "red")]);
        let text = render(&app);
        assert!(text.contains("</> cliws"), "{text}");
        assert!(text.contains("🧪  lab"), "{text}");
    }

    #[test]
    fn truncation_by_screen_width() {
        assert_eq!(truncate_left(r"D:\Learning\bash", 8), "…ng\\bash");
    }

    #[test]
    fn screen_cells_keep_colors_and_attributes() {
        let mut session = Session::detached(crate::pty::Size::new(2, 10));
        session.feed(b"\x1b[1;31mA\x1b[0m\x1b[48;2;1;2;3mB");
        let area = Rect::new(0, 0, 10, 2);
        let mut buf = Buffer::empty(area);
        draw_screen(session.screen(), area, &mut buf);
        assert_eq!(buf[(0, 0)].symbol(), "A");
        assert_eq!(buf[(0, 0)].fg, Color::Indexed(1));
        assert!(buf[(0, 0)].modifier.contains(Modifier::BOLD));
        assert_eq!(buf[(1, 0)].bg, Color::Rgb(1, 2, 3));
    }
}
