//! TUI state and everything that changes it. Drawing lives in `render.rs`.
//!
//! Keys go to the focused session unchanged. The only exception is the prefix
//! key, which makes the next key a termdock command. termdock never types
//! into a session on its own.

use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};

use crate::adapters::{self, ToolId};
use crate::color::Rgb;
use crate::config::Config;
use crate::detect;
use crate::git;
use crate::launcher;
use crate::paths::Paths;
use crate::pty::{self, Session, Size, SpawnSpec};
use crate::state::State;
use crate::workspaces::{self, WorkspaceOptions};

use super::activity::{Activity, Tracker};
use super::form::{FormAction, Menu, MenuAction, MenuItem, WorkspaceForm};
use super::keys::{self, Prefix};
use super::layout::{self, Areas};

/// How often the git status in the corner is refreshed.
const GIT_REFRESH: Duration = Duration::from_secs(3);
/// How often config.toml and state.json are checked for outside changes.
const RELOAD_CHECK: Duration = Duration::from_secs(2);
/// How long a status-bar message stays.
const NOTE_FOR: Duration = Duration::from_secs(5);
/// Lines scrolled per mouse-wheel step.
const WHEEL_LINES: usize = 3;

/// Everything the event loop feeds into the app.
pub enum Msg {
    Input(Vec<Event>),
    Output(u64, Vec<u8>),
    Closed(u64),
    Git(PathBuf, Option<GitLine>),
}

/// The git summary in the bottom-right corner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitLine {
    pub repo: String,
    pub status: String,
    pub tone: Tone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Warn,
    Bad,
    Info,
}

/// Where a session runs.
#[derive(Debug, Clone)]
pub struct Target {
    pub workspace: Option<String>,
    pub dir: PathBuf,
    pub name: String,
    pub icon: Option<String>,
    pub rgb: Option<Rgb>,
}

/// What a session runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    Shell,
    Tool {
        tool: ToolId,
        profile: Option<String>,
    },
}

impl Launch {
    pub fn label(&self) -> String {
        match self {
            Launch::Shell => "shell".to_owned(),
            Launch::Tool {
                tool,
                profile: None,
            } => tool.to_string(),
            Launch::Tool {
                tool,
                profile: Some(profile),
            } => format!("{tool}:{profile}"),
        }
    }
}

pub struct Tab {
    pub id: u64,
    pub target: Target,
    pub launch: Launch,
    pub session: Session,
    pub exit: Option<u32>,
    pub tracker: Tracker,
    /// Lines scrolled back into history; 0 shows the live screen.
    pub scroll: usize,
    /// The badge last drawn, so background output only redraws when it changes.
    shown: Activity,
}

impl Tab {
    pub fn title(&self) -> String {
        format!("{}: {}", self.target.name, self.launch.label())
    }

    pub fn activity(&self, now: Instant) -> Activity {
        self.tracker.state(now, self.session.bells())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Terminal,
    Sidebar,
}

pub enum Popup {
    /// What to start in a folder: a shell, a CLI, or a profile.
    Open {
        target: Target,
        menu: Menu<Launch>,
    },
    /// Where to start a new session: the current folder or a workspace.
    Where(Menu<Option<String>>),
    NewWorkspace(WorkspaceForm),
    Confirm(Confirm),
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    CloseTab(u64),
    Quit,
}

pub struct Note {
    pub text: String,
    pub tone: Tone,
    until: Instant,
}

pub struct App {
    pub paths: Paths,
    pub config: Config,
    pub state: State,
    /// Workspace names, most recently used first.
    pub recent: Vec<String>,
    pub tools: Vec<(ToolId, bool)>,
    node: Option<PathBuf>,
    git: Option<PathBuf>,
    pub prefix: Prefix,
    pub tabs: Vec<Tab>,
    pub active: usize,
    next_id: u64,
    pub sidebar_visible: bool,
    /// Sidebar selection: 0 is the new-workspace button, then `recent[i - 1]`.
    pub selected: usize,
    pub focus: Focus,
    pub prefix_armed: bool,
    pub popup: Option<Popup>,
    pub scroll_mode: bool,
    pub note: Option<Note>,
    /// Git summary and the folder it belongs to.
    pub git_line: Option<(PathBuf, Option<GitLine>)>,
    git_pending: bool,
    git_fetched: Option<Instant>,
    stamps: (Option<SystemTime>, Option<SystemTime>),
    last_reload_check: Instant,
    /// Terminal width and height.
    pub size: (u16, u16),
    tx: Sender<Msg>,
    pub quit: bool,
    pub dirty: bool,
}

impl App {
    pub fn new(paths: Paths, config: Config, tx: Sender<Msg>, size: (u16, u16)) -> Self {
        let prefix = config
            .tui
            .prefix
            .as_deref()
            .and_then(|text| Prefix::parse(text).ok())
            .unwrap_or_default();
        let tools = adapters::all()
            .iter()
            .map(|adapter| {
                (
                    adapter.id(),
                    detect::find_binary(adapter.binary_name(), &paths).is_some(),
                )
            })
            .collect();
        let node = detect::find_binary("node", &paths);
        let git = detect::find_binary("git", &paths);
        let state = State::load(&paths.state_file());
        let stamps = (
            modified(&paths.config_file()),
            modified(&paths.state_file()),
        );
        let mut app = Self {
            paths,
            config,
            state,
            recent: Vec::new(),
            tools,
            node,
            git,
            prefix,
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            sidebar_visible: true,
            selected: 0,
            focus: Focus::Sidebar,
            prefix_armed: false,
            popup: None,
            scroll_mode: false,
            note: None,
            git_line: None,
            git_pending: false,
            git_fetched: None,
            stamps,
            last_reload_check: Instant::now(),
            size,
            tx,
            quit: false,
            dirty: true,
        };
        app.refresh_recent(None);
        if !app.recent.is_empty() {
            app.selected = 1;
        }
        app
    }

    pub fn areas(&self) -> Areas {
        layout::areas(
            Rect::new(0, 0, self.size.0, self.size.1),
            self.sidebar_visible,
        )
    }

    pub fn term_size(&self) -> Size {
        let term = self.areas().term;
        Size::new(term.height, term.width)
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn selected_workspace(&self) -> Option<&str> {
        self.selected
            .checked_sub(1)
            .and_then(|i| self.recent.get(i))
            .map(String::as_str)
    }

    pub fn running_count(&mut self) -> usize {
        self.tabs
            .iter_mut()
            .filter_map(|tab| tab.session.is_running().then_some(()))
            .count()
    }

    fn note(&mut self, text: impl Into<String>, tone: Tone) {
        let text = text.into();
        if tone == Tone::Bad {
            tracing::warn!(%text, "tui error");
        }
        self.note = Some(Note {
            text,
            tone,
            until: Instant::now() + NOTE_FOR,
        });
        self.dirty = true;
    }

    // ----- messages -----

    pub fn handle(&mut self, msg: Msg, now: Instant) {
        match msg {
            Msg::Input(events) => self.on_input(events, now),
            Msg::Output(id, bytes) => self.on_output(id, &bytes, now),
            Msg::Closed(id) => {
                if let Some(index) = self.tab_index(id) {
                    self.poll_exit(index);
                }
            }
            Msg::Git(dir, line) => {
                self.git_pending = false;
                self.git_fetched = Some(now);
                self.git_line = Some((dir, line));
                self.dirty = true;
            }
        }
    }

    fn tab_index(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    fn on_output(&mut self, id: u64, bytes: &[u8], now: Instant) {
        let Some(index) = self.tab_index(id) else {
            return;
        };
        let tab = &mut self.tabs[index];
        tab.session.feed(bytes);
        tab.tracker.output(now);
        if index == self.active {
            self.dirty = true;
        } else {
            self.refresh_badge(index, now);
        }
    }

    fn refresh_badge(&mut self, index: usize, now: Instant) {
        let tab = &mut self.tabs[index];
        let activity = tab.activity(now);
        if activity != tab.shown {
            tab.shown = activity;
            self.dirty = true;
        }
    }

    fn poll_exit(&mut self, index: usize) {
        let tab = &mut self.tabs[index];
        if tab.exit.is_none()
            && let Some(code) = tab.session.try_wait()
        {
            tab.exit = Some(code);
            // Keep the final screen; release the pseudo-terminal.
            tab.session.close();
            tracing::info!(tab = %tab.title(), code, "session ended");
            self.dirty = true;
        }
    }

    /// Periodic work: exits, badges, notes, outside config changes, git status.
    pub fn tick(&mut self, now: Instant) {
        for index in 0..self.tabs.len() {
            self.poll_exit(index);
        }
        if let Some(tab) = self.tabs.get_mut(self.active) {
            let bells = tab.session.bells();
            tab.tracker.seen(now, bells);
            tab.shown = Activity::Seen;
        }
        for index in 0..self.tabs.len() {
            if index != self.active {
                self.refresh_badge(index, now);
            }
        }
        if self.note.as_ref().is_some_and(|note| now >= note.until) {
            self.note = None;
            self.dirty = true;
        }
        if now.duration_since(self.last_reload_check) >= RELOAD_CHECK {
            self.last_reload_check = now;
            self.reload_if_changed();
        }
        self.refresh_git(now);
    }

    fn reload_if_changed(&mut self) {
        let stamps = (
            modified(&self.paths.config_file()),
            modified(&self.paths.state_file()),
        );
        if stamps != self.stamps {
            self.reload();
        }
    }

    /// Re-read config.toml and state.json, keeping the sidebar selection.
    fn reload(&mut self) {
        self.stamps = (
            modified(&self.paths.config_file()),
            modified(&self.paths.state_file()),
        );
        match Config::load(&self.paths.config_file()) {
            Ok(config) => self.config = config,
            Err(err) => self.note(format!("config.toml: {err:#}"), Tone::Bad),
        }
        self.state = State::load(&self.paths.state_file());
        let keep = self.selected_workspace().map(str::to_owned);
        self.refresh_recent(keep.as_deref());
        self.dirty = true;
    }

    fn refresh_recent(&mut self, keep: Option<&str>) {
        self.recent = self
            .state
            .most_recent_first(self.config.workspaces.keys().map(String::as_str))
            .into_iter()
            .map(str::to_owned)
            .collect();
        if let Some(name) = keep
            && let Some(index) = self.recent.iter().position(|n| n == name)
        {
            self.selected = index + 1;
        }
        self.selected = self.selected.min(self.recent.len());
    }

    /// The folder whose git status the corner shows: the selected workspace
    /// while browsing the sidebar, otherwise the active tab's folder.
    pub fn git_dir(&self) -> Option<PathBuf> {
        let workspace_dir = || {
            self.selected_workspace()
                .and_then(|name| self.config.workspaces.get(name))
                .map(|ws| ws.dir.clone())
        };
        if self.focus == Focus::Sidebar
            && let Some(dir) = workspace_dir()
        {
            return Some(dir);
        }
        match self.active_tab() {
            Some(tab) => Some(
                tab.session
                    .reported_cwd()
                    .map_or_else(|| tab.target.dir.clone(), |dir| dir.to_path_buf()),
            ),
            None => workspace_dir(),
        }
    }

    fn refresh_git(&mut self, now: Instant) {
        let Some(git) = self.git.clone() else {
            return;
        };
        let Some(dir) = self.git_dir() else {
            if self.git_line.take().is_some() {
                self.dirty = true;
            }
            return;
        };
        let same_dir = self
            .git_line
            .as_ref()
            .is_some_and(|(shown, _)| *shown == dir);
        let fresh = self
            .git_fetched
            .is_some_and(|at| now.duration_since(at) < GIT_REFRESH);
        if self.git_pending || (same_dir && fresh) {
            return;
        }
        self.git_pending = true;
        let tx = self.tx.clone();
        // git can be slow on big repos: never on the UI thread.
        let spawned = thread::Builder::new()
            .name("git-status".into())
            .spawn(move || {
                let line = git_line(&git, &dir);
                let _ = tx.send(Msg::Git(dir, line));
            });
        if spawned.is_err() {
            self.git_pending = false;
        }
    }

    // ----- input -----

    fn on_input(&mut self, events: Vec<Event>, now: Instant) {
        // Windows delivers a paste as a burst of key presses. A burst of text
        // with a line break in it is a paste, not typing: send it as one
        // paste so a multi-line prompt isn't submitted line by line.
        if self.popup.is_none()
            && !self.prefix_armed
            && self.focus == Focus::Terminal
            && let Some(text) = paste_text(&events)
        {
            self.paste(&text);
            return;
        }
        for event in events {
            match event {
                Event::Key(key) if key.kind != KeyEventKind::Release => self.on_key(key, now),
                Event::Mouse(mouse) => self.on_mouse(mouse, now),
                Event::Paste(text) => self.paste(&text),
                Event::Resize(width, height) => self.resize(width, height),
                _ => {}
            }
        }
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        self.size = (width, height);
        self.resize_sessions();
    }

    fn resize_sessions(&mut self) {
        let size = self.term_size();
        for tab in &mut self.tabs {
            tab.session.resize(size);
        }
        self.dirty = true;
    }

    pub fn on_key(&mut self, key: KeyEvent, now: Instant) {
        self.dirty = true;
        if self.popup.is_some() {
            self.popup_key(&key, now);
        } else if self.prefix_armed {
            self.prefix_armed = false;
            self.command_key(&key, now);
        } else if self.prefix.matches(&key) {
            self.prefix_armed = true;
        } else if self.scroll_mode {
            self.scroll_key(&key);
        } else {
            match self.focus {
                Focus::Sidebar => self.sidebar_key(&key, now),
                Focus::Terminal => self.terminal_key(&key, now),
            }
        }
    }

    fn terminal_key(&mut self, key: &KeyEvent, now: Instant) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            self.focus = Focus::Sidebar;
            return;
        };
        if tab.exit.is_some() {
            match key.code {
                KeyCode::Char('r') => self.restart(self.active, now),
                KeyCode::Char('x') | KeyCode::Enter | KeyCode::Esc => self.close_tab(self.active),
                _ => {}
            }
            return;
        }
        let app_cursor = tab.session.screen().application_cursor();
        if let Some(bytes) = keys::encode_key(key, app_cursor) {
            if tab.scroll > 0 {
                tab.scroll = tab.session.set_scrollback(0);
            }
            tab.session.send(bytes);
        }
    }

    fn sidebar_key(&mut self, key: &KeyEvent, now: Instant) {
        let last = self.recent.len();
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.selected = (self.selected + 1).min(last),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = last,
            KeyCode::Enter | KeyCode::Char(' ') => self.activate_sidebar(),
            KeyCode::Char('a' | '+' | 'n') => self.open_new_workspace(),
            KeyCode::Char('q') => self.request_quit(),
            KeyCode::Esc | KeyCode::Tab | KeyCode::Right if !self.tabs.is_empty() => {
                self.focus_terminal(now);
            }
            _ => {}
        }
    }

    fn activate_sidebar(&mut self) {
        match self.selected_workspace().map(str::to_owned) {
            None => self.open_new_workspace(),
            Some(name) => match self.workspace_target(&name) {
                Some(target) => self.popup = Some(self.open_menu(target)),
                None => self.note(format!("workspace {name:?} is gone"), Tone::Bad),
            },
        }
    }

    fn command_key(&mut self, key: &KeyEvent, now: Instant) {
        if self.prefix.matches(key) {
            // Pressing the prefix twice sends it to the session.
            let byte = self.prefix.byte();
            if let Some(tab) = self.tabs.get_mut(self.active) {
                tab.session.send(vec![byte]);
            }
            return;
        }
        match key.code {
            KeyCode::Char('n') | KeyCode::Char('c') => self.popup = Some(self.where_menu()),
            KeyCode::Char('w') => {
                if !self.sidebar_visible {
                    self.sidebar_visible = true;
                    self.resize_sessions();
                }
                self.focus = Focus::Sidebar;
            }
            KeyCode::Char('a') | KeyCode::Char('+') => self.open_new_workspace(),
            KeyCode::Char(c @ '1'..='9') => {
                let index = c as usize - '1' as usize;
                if index < self.tabs.len() {
                    self.switch_to(index, now);
                } else {
                    self.note(format!("there is no tab {c}"), Tone::Info);
                }
            }
            KeyCode::Left | KeyCode::Char('p') => self.step_tab(-1, now),
            KeyCode::Right | KeyCode::Tab => self.step_tab(1, now),
            KeyCode::Char('x') => self.request_close(),
            KeyCode::Char('r') => match self.tabs.get(self.active) {
                Some(tab) if tab.exit.is_some() => self.restart(self.active, now),
                Some(_) => self.note("this session is still running", Tone::Info),
                None => {}
            },
            KeyCode::Char('b') => {
                self.sidebar_visible = !self.sidebar_visible;
                if !self.sidebar_visible && self.focus == Focus::Sidebar && !self.tabs.is_empty() {
                    self.focus = Focus::Terminal;
                }
                self.resize_sessions();
            }
            KeyCode::Char('[') | KeyCode::PageUp => self.enter_scroll_mode(),
            KeyCode::Char('?') | KeyCode::Char('h') => self.popup = Some(Popup::Help),
            KeyCode::Char('q') => self.request_quit(),
            KeyCode::Esc => {}
            _ => {
                let help = format!("{} then ? lists the commands", self.prefix.label());
                self.note(help, Tone::Info);
            }
        }
    }

    fn enter_scroll_mode(&mut self) {
        match self.tabs.get(self.active) {
            Some(tab) if tab.session.screen().alternate_screen() => {
                self.note(
                    "this program uses the full screen, so it has no history to scroll",
                    Tone::Info,
                );
            }
            Some(_) => {
                self.scroll_mode = true;
                self.scroll_by(self.page() as isize);
            }
            None => {}
        }
    }

    fn page(&self) -> usize {
        usize::from(self.term_size().rows.saturating_sub(1)).max(1)
    }

    fn scroll_key(&mut self, key: &KeyEvent) {
        let page = self.page() as isize;
        let delta = match key.code {
            KeyCode::Up | KeyCode::Char('k') => 1,
            KeyCode::Down | KeyCode::Char('j') => -1,
            KeyCode::PageUp | KeyCode::Char('b') => page,
            KeyCode::PageDown | KeyCode::Char('f' | ' ') => -page,
            KeyCode::Home | KeyCode::Char('g') => isize::MAX / 2,
            KeyCode::End | KeyCode::Char('G') => isize::MIN / 2,
            _ => {
                self.scroll_mode = false;
                self.scroll_by(isize::MIN / 2);
                return;
            }
        };
        self.scroll_by(delta);
    }

    /// Scroll the active tab's view; positive goes back into history.
    fn scroll_by(&mut self, delta: isize) {
        if let Some(tab) = self.tabs.get_mut(self.active) {
            let wanted = (tab.scroll as isize).saturating_add(delta).max(0) as usize;
            tab.scroll = tab.session.set_scrollback(wanted);
            self.dirty = true;
        }
    }

    fn popup_key(&mut self, key: &KeyEvent, now: Instant) {
        let Some(popup) = self.popup.as_mut() else {
            return;
        };
        match popup {
            Popup::Help => self.popup = None,
            Popup::Confirm(confirm) => {
                let confirm = *confirm;
                match key.code {
                    KeyCode::Char('y' | 'Y') | KeyCode::Enter => {
                        self.popup = None;
                        match confirm {
                            Confirm::Quit => self.quit = true,
                            Confirm::CloseTab(id) => {
                                if let Some(index) = self.tab_index(id) {
                                    self.close_tab(index);
                                }
                            }
                        }
                    }
                    KeyCode::Char('n' | 'N') | KeyCode::Esc => self.popup = None,
                    _ => {}
                }
            }
            Popup::NewWorkspace(form) => match form.handle(key) {
                FormAction::None => {}
                FormAction::Cancel => self.popup = None,
                FormAction::Submit => self.submit_new_workspace(),
            },
            Popup::Open { menu, .. } => match menu.handle(key) {
                MenuAction::None => {}
                MenuAction::Cancel => self.popup = None,
                MenuAction::Pick(_) => self.pick_open(now),
            },
            Popup::Where(menu) => match menu.handle(key) {
                MenuAction::None => {}
                MenuAction::Cancel => self.popup = None,
                MenuAction::Pick(_) => self.pick_where(),
            },
        }
    }

    /// Start what's selected in the Open menu.
    fn pick_open(&mut self, now: Instant) {
        if let Some(Popup::Open { target, menu }) = self.popup.take() {
            let launch = menu.items[menu.selected].value.clone();
            self.launch(target, launch, now);
        }
    }

    /// Go from the Where menu to the Open menu for the chosen folder.
    fn pick_where(&mut self) {
        if let Some(Popup::Where(menu)) = self.popup.take() {
            let target = match &menu.items[menu.selected].value {
                None => Some(self.current_folder_target()),
                Some(name) => self.workspace_target(name),
            };
            if let Some(target) = target {
                self.popup = Some(self.open_menu(target));
            }
        }
    }

    fn submit_new_workspace(&mut self) {
        let Some(Popup::NewWorkspace(form)) = &self.popup else {
            return;
        };
        let (name, dir, icon, color) = form.values();
        let result = workspaces::create(&self.paths, &name, WorkspaceOptions { dir, icon, color });
        match result {
            Ok(created) => {
                self.popup = None;
                self.reload();
                self.refresh_recent(Some(&name));
                self.focus = Focus::Sidebar;
                let mut text = format!("Saved workspace {}", created.workspace.label(&name));
                if !created.same_folder_as.is_empty() {
                    text.push_str(&format!(
                        " (same folder as {})",
                        created.same_folder_as.join(", ")
                    ));
                }
                self.note(text, Tone::Good);
            }
            Err(err) => {
                if let Some(Popup::NewWorkspace(form)) = &mut self.popup {
                    form.error = Some(format!("{err:#}"));
                }
            }
        }
    }

    fn on_mouse(&mut self, mouse: MouseEvent, now: Instant) {
        let (x, y) = (mouse.column, mouse.row);
        let at = Position::new(x, y);
        let click = matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left));
        let wheel = match mouse.kind {
            MouseEventKind::ScrollUp => -1,
            MouseEventKind::ScrollDown => 1,
            _ => 0,
        };

        if self.popup.is_some() {
            self.popup_mouse(x, y, click, wheel, now);
            return;
        }
        let areas = self.areas();
        if let Some(sidebar) = areas.sidebar
            && sidebar.contains(at)
        {
            if wheel != 0 {
                self.selected =
                    (self.selected as isize + wheel).clamp(0, self.recent.len() as isize) as usize;
                self.dirty = true;
            } else if click {
                let rows = layout::sidebar_rows(sidebar, self.recent.len(), self.selected);
                self.focus = Focus::Sidebar;
                if rows.button.contains(at) {
                    self.selected = 0;
                    self.open_new_workspace();
                } else if let Some((_, index)) = rows.items.iter().find(|(row, _)| row.contains(at))
                {
                    self.selected = index + 1;
                    self.activate_sidebar();
                }
                self.dirty = true;
            }
            return;
        }
        if areas.tabs.contains(at) {
            if click {
                let widths = super::render::tab_widths(self, now);
                let slots = layout::tab_slots(&widths, areas.tabs, self.active);
                if let Some(index) = slots
                    .iter()
                    .position(|slot| slot.is_some_and(|r| r.contains(at)))
                {
                    self.switch_to(index, now);
                }
            } else if wheel != 0 {
                self.step_tab(wheel, now);
            }
            return;
        }
        if areas.term.contains(at) {
            if click && self.focus != Focus::Terminal && !self.tabs.is_empty() {
                self.focus_terminal(now);
            }
            let Some(tab) = self.tabs.get_mut(self.active) else {
                return;
            };
            let screen = tab.session.screen();
            let mode = screen.mouse_protocol_mode();
            if tab.exit.is_none() && tab.scroll == 0 && mode != vt100::MouseProtocolMode::None {
                if let Some(bytes) = keys::encode_mouse(
                    mouse.kind,
                    mouse.modifiers,
                    x - areas.term.x,
                    y - areas.term.y,
                    mode,
                    screen.mouse_protocol_encoding(),
                ) {
                    tab.session.send(bytes);
                }
            } else if wheel != 0 && !screen.alternate_screen() {
                self.scroll_by(-wheel * WHEEL_LINES as isize);
                if self.tabs[self.active].scroll == 0 {
                    self.scroll_mode = false;
                }
            }
        }
    }

    fn popup_mouse(&mut self, x: u16, y: u16, click: bool, wheel: isize, now: Instant) {
        let area = Rect::new(0, 0, self.size.0, self.size.1);
        let (menu_box, count) = match &self.popup {
            Some(Popup::Open { menu, .. }) => {
                (super::render::open_menu_box(area, menu), menu.items.len())
            }
            Some(Popup::Where(menu)) => {
                (super::render::where_menu_box(area, menu), menu.items.len())
            }
            _ => return,
        };
        let hit = layout::menu_hit(&menu_box, count, x, y);
        match self.popup.as_mut() {
            Some(Popup::Open { menu, .. }) => {
                if wheel != 0 {
                    menu.step(wheel);
                } else if click && hit.is_some_and(|i| menu.select(i)) {
                    self.pick_open(now);
                }
            }
            Some(Popup::Where(menu)) => {
                if wheel != 0 {
                    menu.step(wheel);
                } else if click && hit.is_some_and(|i| menu.select(i)) {
                    self.pick_where();
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn paste(&mut self, text: &str) {
        self.dirty = true;
        if let Some(Popup::NewWorkspace(form)) = &mut self.popup {
            form.paste(text);
            return;
        }
        if self.popup.is_some() || self.focus != Focus::Terminal {
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        if tab.exit.is_some() {
            return;
        }
        if tab.scroll > 0 {
            tab.scroll = tab.session.set_scrollback(0);
        }
        let bracketed = tab.session.screen().bracketed_paste();
        tab.session.send(paste_bytes(text, bracketed));
    }

    // ----- actions -----

    fn focus_terminal(&mut self, now: Instant) {
        self.focus = Focus::Terminal;
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.tracker.seen(now, tab.session.bells());
        }
        self.dirty = true;
    }

    fn switch_to(&mut self, index: usize, now: Instant) {
        if index >= self.tabs.len() {
            return;
        }
        if let Some(old) = self.tabs.get_mut(self.active) {
            old.tracker.seen(now, old.session.bells());
        }
        self.active = index;
        self.scroll_mode = false;
        self.focus_terminal(now);
    }

    fn step_tab(&mut self, delta: isize, now: Instant) {
        if self.tabs.is_empty() {
            return;
        }
        let len = self.tabs.len() as isize;
        let next = (self.active as isize + delta).rem_euclid(len) as usize;
        self.switch_to(next, now);
    }

    fn open_new_workspace(&mut self) {
        let folder = self
            .active_tab()
            .map_or_else(|| self.paths.cwd.clone(), |tab| tab.target.dir.clone());
        self.popup = Some(Popup::NewWorkspace(WorkspaceForm::new(&folder)));
        self.dirty = true;
    }

    fn request_close(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        if tab.session.is_running() {
            self.popup = Some(Popup::Confirm(Confirm::CloseTab(tab.id)));
        } else {
            self.close_tab(self.active);
        }
    }

    fn request_quit(&mut self) {
        if self.running_count() > 0 {
            self.popup = Some(Popup::Confirm(Confirm::Quit));
        } else {
            self.quit = true;
        }
    }

    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        let mut tab = self.tabs.remove(index);
        tab.session.close();
        if self.active > index || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.tabs.is_empty() {
            self.focus = Focus::Sidebar;
        }
        self.scroll_mode = false;
        self.dirty = true;
    }

    fn restart(&mut self, index: usize, now: Instant) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let (target, launch) = (tab.target.clone(), tab.launch.clone());
        let id = self.next_id;
        match self.spawn(id, &target, &launch) {
            Ok(session) => {
                self.next_id += 1;
                let tab = &mut self.tabs[index];
                tab.id = id;
                tab.session = session;
                tab.exit = None;
                tab.scroll = 0;
                tab.tracker = Tracker::default();
                tab.tracker.seen(now, 0);
                self.dirty = true;
            }
            Err(err) => self.note(format!("{err:#}"), Tone::Bad),
        }
    }

    /// Open a new tab running `launch` in `target`.
    pub fn launch(&mut self, target: Target, launch: Launch, now: Instant) {
        let id = self.next_id;
        match self.spawn(id, &target, &launch) {
            Ok(session) => {
                self.next_id += 1;
                if let Some(name) = &target.workspace {
                    workspaces::mark_used(&self.paths, name);
                    self.reload();
                }
                self.add_tab(id, target, launch, session, now);
            }
            Err(err) => self.note(format!("{err:#}"), Tone::Bad),
        }
    }

    /// Add a tab around an existing session and focus it.
    pub fn add_tab(
        &mut self,
        id: u64,
        target: Target,
        launch: Launch,
        session: Session,
        now: Instant,
    ) {
        let mut tracker = Tracker::default();
        tracker.seen(now, 0);
        self.tabs.push(Tab {
            id,
            target,
            launch,
            session,
            exit: None,
            tracker,
            scroll: 0,
            shown: Activity::Seen,
        });
        let index = self.tabs.len() - 1;
        self.switch_to(index, now);
    }

    fn spawn(&self, id: u64, target: &Target, launch: &Launch) -> Result<Session> {
        let mut env: Vec<(String, std::ffi::OsString)> = Vec::new();
        if let Some(name) = &target.workspace {
            env.push(("TERMDOCK_WORKSPACE".to_owned(), name.into()));
        }
        let spec = match launch {
            Launch::Shell => SpawnSpec {
                program: workspaces::shell_program(&self.config, &self.paths)?,
                args: Vec::new(),
                cwd: target.dir.clone(),
                env,
            },
            Launch::Tool { tool, profile } => {
                let profile = profile
                    .as_deref()
                    .map(|name| self.config.profile(name).map(|p| (name, p)))
                    .transpose()?;
                let plan = launcher::plan(Some(*tool), profile, &[], |adapter| {
                    detect::find_binary(adapter.binary_name(), &self.paths)
                })?;
                if let Some(dir) = profile.and_then(|(_, p)| p.config_dir.as_ref()) {
                    // First run with a new config dir: the tool runs its own login inside it.
                    fs::create_dir_all(dir)
                        .with_context(|| format!("creating {}", dir.display()))?;
                }
                env.extend(plan.env);
                // The folder picked in the TUI wins over a profile's cwd.
                SpawnSpec {
                    program: plan.program,
                    args: plan.args,
                    cwd: target.dir.clone(),
                    env,
                }
            }
        };
        let tx = self.tx.clone();
        let session = Session::spawn(
            &spec,
            self.term_size(),
            self.node.as_deref(),
            move |event| {
                let msg = match event {
                    pty::Event::Output(bytes) => Msg::Output(id, bytes),
                    pty::Event::Closed => Msg::Closed(id),
                };
                let _ = tx.send(msg);
            },
        )?;
        tracing::info!(target = %target.name, what = %launch.label(), "tab opened");
        Ok(session)
    }

    pub fn workspace_target(&self, name: &str) -> Option<Target> {
        let ws = self.config.workspaces.get(name)?;
        Some(Target {
            workspace: Some(name.to_owned()),
            dir: ws.dir.clone(),
            name: name.to_owned(),
            icon: ws.symbol().map(str::to_owned),
            rgb: ws.rgb(),
        })
    }

    pub fn current_folder_target(&self) -> Target {
        let dir = self.paths.cwd.clone();
        let name = dir.file_name().map_or_else(
            || dir.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        Target {
            workspace: None,
            dir,
            name,
            icon: None,
            rgb: None,
        }
    }

    /// The Open menu: a shell, each CLI, then each profile.
    pub fn open_menu(&self, target: Target) -> Popup {
        let shell = workspaces::shell_program(&self.config, &self.paths)
            .ok()
            .and_then(|path| path.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let mut items = vec![MenuItem::new(Launch::Shell, "Shell").detail(shell)];
        let installed = |tool: ToolId| self.tools.iter().any(|(id, found)| *id == tool && *found);
        for (tool, found) in &self.tools {
            let adapter = adapters::get(*tool);
            items.push(
                MenuItem::new(
                    Launch::Tool {
                        tool: *tool,
                        profile: None,
                    },
                    adapter.display_name(),
                )
                .detail(if *found { "" } else { "not installed" })
                .enabled(*found),
            );
        }
        for (name, profile) in &self.config.profiles {
            let found = installed(profile.tool);
            items.push(
                MenuItem::new(
                    Launch::Tool {
                        tool: profile.tool,
                        profile: Some(name.clone()),
                    },
                    format!(
                        "{} · profile {name}",
                        adapters::get(profile.tool).display_name()
                    ),
                )
                .detail(if found { "" } else { "not installed" })
                .enabled(found),
            );
        }
        Popup::Open {
            target,
            menu: Menu::new(items),
        }
    }

    /// The Where menu: the current folder, then workspaces, most recent first.
    pub fn where_menu(&self) -> Popup {
        let mut items = vec![
            MenuItem::new(None, "Current folder").detail(self.paths.cwd.display().to_string()),
        ];
        for name in &self.recent {
            if let Some(ws) = self.config.workspaces.get(name) {
                items.push(
                    MenuItem::new(Some(name.clone()), name.clone())
                        .icon(ws.symbol().map(|s| (s.to_owned(), ws.rgb())))
                        .detail(ws.dir.display().to_string()),
                );
            }
        }
        let mut menu = Menu::new(items);
        if self.recent.is_empty() {
            menu.selected = 0;
        } else {
            menu.selected = 1;
        }
        Popup::Where(menu)
    }

    /// End every session. Called once when the TUI closes.
    pub fn shutdown(&mut self) {
        for tab in &mut self.tabs {
            tab.session.close();
        }
    }
}

/// A burst of plain key presses that contains a line break: a paste.
pub fn paste_text(events: &[Event]) -> Option<String> {
    let mut text = String::new();
    let (mut chars, mut breaks) = (0, 0);
    for event in events {
        let Event::Key(key) = event else {
            return None;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        if !key.modifiers.difference(KeyModifiers::SHIFT).is_empty() {
            return None;
        }
        match key.code {
            KeyCode::Char(c) => {
                text.push(c);
                chars += 1;
            }
            KeyCode::Enter => {
                text.push('\n');
                breaks += 1;
            }
            KeyCode::Tab => text.push('\t'),
            _ => return None,
        }
    }
    (chars >= 1 && breaks >= 1 && chars + breaks >= 3).then_some(text)
}

/// A paste as the program should receive it. Line breaks become CR, as a
/// terminal sends them. Inside bracketed-paste markers, ESC is dropped so
/// pasted text can't end the paste early and turn into key presses.
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let body = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        let body: String = body.chars().filter(|c| *c != '\x1b').collect();
        format!("\x1b[200~{body}\x1b[201~").into_bytes()
    } else {
        body.into_bytes()
    }
}

fn modified(path: &std::path::Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// "repo" and "main ^1 ~2" for the corner, or `None` outside a repository.
fn git_line(git: &std::path::Path, dir: &std::path::Path) -> Option<GitLine> {
    let repo = git::repo_info(git, dir)?;
    let status = git::status(git, dir)?;
    let tone = if status.conflicted > 0 {
        Tone::Bad
    } else if status.is_clean() && status.ahead == 0 && status.behind == 0 {
        Tone::Good
    } else {
        Tone::Warn
    };
    Some(GitLine {
        repo: match repo.subdir {
            Some(subdir) => format!("{} ({subdir})", repo.name),
            None => repo.name,
        },
        status: status.to_string(),
        tone,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new_with_kind(
            code,
            KeyModifiers::NONE,
            KeyEventKind::Press,
        ))
    }

    #[test]
    fn bursts_with_line_breaks_are_pastes() {
        let burst = [
            key(KeyCode::Char('a')),
            key(KeyCode::Enter),
            key(KeyCode::Char('b')),
        ];
        assert_eq!(paste_text(&burst).as_deref(), Some("a\nb"));
        // Typing: one key at a time.
        assert_eq!(paste_text(&[key(KeyCode::Enter)]), None);
        assert_eq!(
            paste_text(&[key(KeyCode::Char('a')), key(KeyCode::Enter)]),
            None
        );
        // Arrows and control keys are never part of a paste.
        let mixed = [
            key(KeyCode::Char('a')),
            key(KeyCode::Enter),
            key(KeyCode::Up),
        ];
        assert_eq!(paste_text(&mixed), None);
    }

    #[test]
    fn pastes_are_bracketed_and_cannot_escape() {
        assert_eq!(paste_bytes("a\r\nb\nc", false), b"a\rb\rc");
        assert_eq!(
            paste_bytes("x\x1b[201~y", true),
            b"\x1b[200~x[201~y\x1b[201~"
        );
    }

    fn app_with_workspaces(names: &[&str]) -> (tempfile::TempDir, App, mpsc::Receiver<Msg>) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        for name in names {
            let dir = tmp.path().join(name);
            fs::create_dir_all(&dir).unwrap();
            workspaces::create(
                &paths,
                name,
                WorkspaceOptions {
                    dir: Some(dir),
                    icon: Some("star".into()),
                    color: Some("blue".into()),
                },
            )
            .unwrap();
        }
        let config = Config::load(&paths.config_file()).unwrap();
        let (tx, rx) = mpsc::channel();
        (tmp, App::new(paths, config, tx, (100, 30)), rx)
    }

    fn press(app: &mut App, code: KeyCode) {
        app.on_key(
            KeyEvent::new_with_kind(code, KeyModifiers::NONE, KeyEventKind::Press),
            Instant::now(),
        );
    }

    fn prefix(app: &mut App) {
        app.on_key(
            KeyEvent::new_with_kind(
                KeyCode::Char(']'),
                KeyModifiers::CONTROL,
                KeyEventKind::Press,
            ),
            Instant::now(),
        );
    }

    #[test]
    fn starts_in_the_sidebar_on_the_most_recent_workspace() {
        let (_tmp, app, _rx) = app_with_workspaces(&["api", "docs"]);
        assert_eq!(app.focus, Focus::Sidebar);
        assert_eq!(app.recent.len(), 2);
        assert_eq!(app.selected, 1);
        assert_eq!(app.selected_workspace(), Some(app.recent[0].as_str()));
    }

    #[test]
    fn enter_on_a_workspace_offers_shell_and_tools() {
        let (_tmp, mut app, _rx) = app_with_workspaces(&["api"]);
        press(&mut app, KeyCode::Enter);
        let Some(Popup::Open { target, menu }) = &app.popup else {
            panic!("expected the open menu");
        };
        assert_eq!(target.workspace.as_deref(), Some("api"));
        assert_eq!(menu.items[0].value, Launch::Shell);
        // Paths::under has an empty PATH: every CLI shows as not installed.
        assert!(menu.items[1..].iter().all(|item| !item.enabled));
        press(&mut app, KeyCode::Esc);
        assert!(app.popup.is_none());
    }

    #[test]
    fn new_workspace_form_saves_through_the_same_code_as_ws_add() {
        let (tmp, mut app, _rx) = app_with_workspaces(&[]);
        assert_eq!(
            app.selected, 0,
            "the button is selected when there are no workspaces"
        );
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.popup, Some(Popup::NewWorkspace(_))));
        for c in "web".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter);
        assert!(app.popup.is_none(), "form should close after saving");
        assert_eq!(app.recent, ["web"]);
        assert_eq!(app.selected_workspace(), Some("web"));
        let config = Config::load(&Paths::under(tmp.path()).config_file()).unwrap();
        assert!(config.workspaces.contains_key("web"));
    }

    #[test]
    fn form_errors_stay_in_the_form() {
        let (_tmp, mut app, _rx) = app_with_workspaces(&["api"]);
        prefix(&mut app);
        press(&mut app, KeyCode::Char('a'));
        for c in "api".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter);
        let Some(Popup::NewWorkspace(form)) = &app.popup else {
            panic!("form should stay open");
        };
        assert!(
            form.error
                .as_deref()
                .unwrap_or("")
                .contains("already exists")
        );
    }

    #[test]
    fn prefix_commands() {
        let (_tmp, mut app, _rx) = app_with_workspaces(&["api"]);
        prefix(&mut app);
        assert!(app.prefix_armed);
        press(&mut app, KeyCode::Char('?'));
        assert!(!app.prefix_armed);
        assert!(matches!(app.popup, Some(Popup::Help)));
        press(&mut app, KeyCode::Char('x'));
        assert!(app.popup.is_none());

        prefix(&mut app);
        press(&mut app, KeyCode::Char('b'));
        assert!(!app.sidebar_visible);
        assert_eq!(app.term_size().cols, 100);

        prefix(&mut app);
        press(&mut app, KeyCode::Char('n'));
        assert!(matches!(app.popup, Some(Popup::Where(_))));
        press(&mut app, KeyCode::Esc);

        prefix(&mut app);
        press(&mut app, KeyCode::Char('q'));
        assert!(app.quit, "nothing running, so quit without asking");
    }

    fn detached_tab(app: &mut App, name: &str) {
        let target = app.workspace_target(name).unwrap();
        let session = Session::detached(app.term_size());
        let id = app.next_id;
        app.next_id += 1;
        app.add_tab(id, target, Launch::Shell, session, Instant::now());
    }

    #[test]
    fn tabs_switch_close_and_track_output() {
        let (_tmp, mut app, _rx) = app_with_workspaces(&["api", "docs"]);
        detached_tab(&mut app, "api");
        detached_tab(&mut app, "docs");
        assert_eq!(app.active, 1);
        assert_eq!(app.focus, Focus::Terminal);

        let first = app.tabs[0].id;
        let t0 = Instant::now();
        app.handle(Msg::Output(first, b"hello".to_vec()), t0);
        assert!(app.tabs[0].session.screen().contents().contains("hello"));
        assert_eq!(app.tabs[0].activity(t0), Activity::Busy);
        assert_eq!(
            app.tabs[0].activity(t0 + Duration::from_secs(5)),
            Activity::Waiting
        );

        prefix(&mut app);
        press(&mut app, KeyCode::Char('1'));
        assert_eq!(app.active, 0);
        app.tick(Instant::now());
        assert_eq!(app.tabs[0].activity(Instant::now()), Activity::Seen);

        // Detached sessions aren't running, so closing doesn't ask.
        prefix(&mut app);
        press(&mut app, KeyCode::Char('x'));
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs[0].target.name, "docs");
        prefix(&mut app);
        press(&mut app, KeyCode::Char('x'));
        assert!(app.tabs.is_empty());
        assert_eq!(app.focus, Focus::Sidebar);
    }

    #[test]
    fn scrolling_back_and_returning_to_live() {
        let (_tmp, mut app, _rx) = app_with_workspaces(&["api"]);
        detached_tab(&mut app, "api");
        let id = app.tabs[0].id;
        let lines: String = (0..100).map(|i| format!("line {i}\r\n")).collect();
        app.handle(Msg::Output(id, lines.into_bytes()), Instant::now());

        prefix(&mut app);
        press(&mut app, KeyCode::Char('['));
        assert!(app.scroll_mode);
        assert!(app.tabs[0].scroll > 0);
        press(&mut app, KeyCode::Esc);
        assert!(!app.scroll_mode);
        assert_eq!(app.tabs[0].scroll, 0);
    }
}
