//! TUI state and everything that changes it. Drawing lives in `render.rs`.
//!
//! Keys go to the focused session unchanged. The only exception is the prefix
//! key, which makes the next key a cliws command. CLI Workspaces never types
//! into a session on its own.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};

use crate::adapters::{self, ToolId};
use crate::color::Rgb;
use crate::config::{Config, folder_and_ancestors, folder_parent};
use crate::detect;
use crate::folders::{self, TreeRow};
use crate::git;
use crate::history::{Resumable, SavedSession};
use crate::launcher::{self, Launch};
use crate::paths::{Paths, comparable_as_is};
use crate::pty::{self, Session, Size};
use crate::state::State;
use crate::workspaces::{self, WorkspaceOptions};

use super::activity::{Activity, Tracker};
use super::form::{FormAction, Menu, MenuAction, MenuItem, TextInput, WorkspaceForm};
use super::keys::{self, Prefix};
use super::layout::{self, Areas};
use super::resume::{Answer, ResumeList};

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
    /// What the thread of the Resume… list with this id says.
    Resume(u64, Answer),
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

pub struct Tab {
    pub id: u64,
    pub target: Target,
    pub launch: Launch,
    /// The saved session it goes on with; `None` when it began a new one.
    pub saved: Option<SavedSession>,
    pub session: Session,
    pub exit: Option<u32>,
    pub tracker: Tracker,
    /// Lines scrolled back into history; 0 shows the live screen.
    pub scroll: usize,
    /// The name the user gave the tab; `None` names it automatically.
    pub name: Option<String>,
    /// The badge last drawn, so background output only redraws when it changes.
    shown: Activity,
    /// `Session::title_changes` when last drawn, for the same reason.
    shown_title: u64,
}

impl Tab {
    /// The user's name for the tab, else the workspace and what the program
    /// says it's doing ("api: ✳ Fix the login test", "api: cmd - npm test"),
    /// or what was started until it sets a title ("api: claude", "api: dev").
    pub fn title(&self) -> String {
        if let Some(name) = &self.name {
            return name.clone();
        }
        let program = self.program();
        if !program.is_empty() {
            return format!("{}: {program}", self.target.name);
        }
        match &self.launch {
            Launch::Command { name } => format!("{}: {name}", self.target.name),
            _ => self.started(),
        }
    }

    /// What the program says it's doing: its title, tidied, or "". Same rules
    /// as `paneProgramTitle` in desktop/ui/app.js.
    pub fn program(&self) -> String {
        let title = self.session.title();
        // The name of a command says more than the path of the shell it runs in.
        if matches!(self.launch, Launch::Command { .. }) && is_exe_path(title) {
            return String::new();
        }
        tidy_title(title)
    }

    /// What was started here, e.g. "api: claude:work", "api: run:dev".
    pub fn started(&self) -> String {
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

/// What the Open menu offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenItem {
    Start(Launch),
    /// Resume…: which saved session is asked next.
    Resume,
}

pub enum Popup {
    /// What to start in a folder: a shell, a CLI, a profile, or a saved session.
    Open {
        target: Target,
        menu: Menu<OpenItem>,
    },
    /// Resume…: pick a saved session.
    Resume(ResumeList),
    /// What is missing, when it doesn't fit in the status bar.
    Message(String),
    /// Where to start a new session: the current folder or a workspace.
    Where(Menu<Option<String>>),
    NewWorkspace(WorkspaceForm),
    /// A name for a tab; empty goes back to the automatic one.
    Rename {
        id: u64,
        input: TextInput,
        /// The text it started with: Enter on it unchanged keeps the tab as it was.
        initial: String,
    },
    Confirm(Confirm),
    Help,
}

#[derive(Debug, Clone)]
pub enum Confirm {
    CloseTab(u64),
    Quit,
    /// Go on with a saved session that may still be running somewhere.
    Resume {
        target: Target,
        found: Box<Resumable>,
    },
}

pub struct Note {
    pub text: String,
    pub tone: Tone,
    until: Instant,
}

/// What a sidebar row shows, without its place: the selection follows this
/// across refreshes and folder toggles, not the row number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarItem {
    /// The "+ New workspace" button.
    Button,
    Folder(String),
    Workspace(String),
}

pub struct App {
    pub paths: Paths,
    pub config: Config,
    pub state: State,
    /// Workspace names, most recently used first.
    pub recent: Vec<String>,
    /// The sidebar rows below the button: folders and workspaces as a tree.
    pub tree: Vec<TreeRow>,
    /// Folders whose contents the sidebar hides. In memory only: all open at start.
    pub collapsed: BTreeSet<String>,
    pub tools: Vec<(ToolId, bool)>,
    node: Option<PathBuf>,
    git: Option<PathBuf>,
    pub prefix: Prefix,
    pub tabs: Vec<Tab>,
    pub active: usize,
    next_id: u64,
    pub sidebar_visible: bool,
    /// Sidebar selection: 0 is the new-workspace button, then `tree[i - 1]`.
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
            tree: Vec::new(),
            collapsed: BTreeSet::new(),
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
        app.refresh_rows(&SidebarItem::Button);
        // Start on the most recently used workspace, ready for Enter.
        if let Some(name) = app.recent.first().cloned() {
            app.select(&SidebarItem::Workspace(name));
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

    /// The selected sidebar row, or `None` on the new-workspace button.
    pub fn selected_row(&self) -> Option<&TreeRow> {
        self.selected.checked_sub(1).and_then(|i| self.tree.get(i))
    }

    pub fn selected_item(&self) -> SidebarItem {
        match self.selected_row() {
            None => SidebarItem::Button,
            Some(TreeRow::Folder { path, .. }) => SidebarItem::Folder(path.clone()),
            Some(TreeRow::Workspace { name, .. }) => SidebarItem::Workspace(name.clone()),
        }
    }

    pub fn selected_workspace(&self) -> Option<&str> {
        match self.selected_row()? {
            TreeRow::Workspace { name, .. } => Some(name),
            TreeRow::Folder { .. } => None,
        }
    }

    pub fn selected_folder(&self) -> Option<&str> {
        match self.selected_row()? {
            TreeRow::Folder { path, .. } => Some(path),
            TreeRow::Workspace { .. } => None,
        }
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
        self.show_note(text, tone);
    }

    /// The same for a text that isn't for the log.
    fn show_note(&mut self, text: String, tone: Tone) {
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
            Msg::Resume(id, answer) => self.on_resume(id, answer, now),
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
        // A new title changes the tab's name, even in the background.
        let tab = &mut self.tabs[index];
        if tab.session.title_changes() != tab.shown_title {
            tab.shown_title = tab.session.title_changes();
            self.dirty = true;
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
            // Not its title: that is the program's, and may say what a conversation is about.
            tracing::info!(tab = %tab.started(), code, "session ended");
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
            Err(err) => {
                // Not why: the message quotes the config, and so a command's line.
                tracing::warn!("config.toml can't be read");
                self.show_note(format!("config.toml: {err:#}"), Tone::Bad);
            }
        }
        self.state = State::load(&self.paths.state_file());
        let keep = self.selected_item();
        self.refresh_rows(&keep);
        self.dirty = true;
    }

    /// Rebuild the recent list and the sidebar tree, keeping the selection on `keep`.
    fn refresh_rows(&mut self, keep: &SidebarItem) {
        self.recent = self
            .state
            .most_recent_first(self.config.workspaces.keys().map(String::as_str))
            .into_iter()
            .map(str::to_owned)
            .collect();
        self.collapsed.retain(|path| self.config.has_folder(path));
        self.tree = folders::tree(&self.config, &self.state, &self.collapsed);
        self.select(keep);
    }

    /// The sidebar index of `item` (0 is the button), if it's shown.
    fn row_of(&self, item: &SidebarItem) -> Option<usize> {
        let found = |row: &TreeRow| match (item, row) {
            (SidebarItem::Folder(want), TreeRow::Folder { path, .. }) => want == path,
            (SidebarItem::Workspace(want), TreeRow::Workspace { name, .. }) => want == name,
            _ => false,
        };
        match item {
            SidebarItem::Button => Some(0),
            _ => self.tree.iter().position(found).map(|i| i + 1),
        }
    }

    /// Select `item`. If a collapsed folder hides it, select that folder; if
    /// it's gone, stay at the same place in the list.
    fn select(&mut self, item: &SidebarItem) {
        let folder = match item {
            SidebarItem::Button => None,
            SidebarItem::Folder(path) => Some(path.as_str()),
            SidebarItem::Workspace(name) => self
                .config
                .workspaces
                .get(name)
                .and_then(|ws| ws.folder.as_deref()),
        };
        let found = self.row_of(item).or_else(|| {
            // The innermost folder above it that is shown.
            folder_and_ancestors(folder?)
                .into_iter()
                .rev()
                .find_map(|path| self.row_of(&SidebarItem::Folder(path.to_owned())))
        });
        self.selected = found.unwrap_or(self.selected).min(self.tree.len());
    }

    /// Show or hide what's in a folder. The selection stays where it is.
    fn set_collapsed(&mut self, path: &str, collapsed: bool) {
        let keep = self.selected_item();
        if collapsed {
            self.collapsed.insert(path.to_owned());
        } else {
            self.collapsed.remove(path);
        }
        self.refresh_rows(&keep);
    }

    fn toggle_folder(&mut self, path: &str) {
        let collapsed = self.collapsed.contains(path);
        self.set_collapsed(path, !collapsed);
    }

    /// → on a folder: open it if it's closed, or go to the first thing in it.
    fn expand_or_enter(&mut self) {
        let Some(TreeRow::Folder { path, depth }) = self.selected_row().cloned() else {
            return;
        };
        if self.collapsed.contains(&path) {
            self.set_collapsed(&path, false);
            return;
        }
        // A folder's contents come right after it, one level deeper.
        if self
            .tree
            .get(self.selected)
            .is_some_and(|next| next.depth() == depth + 1)
        {
            self.selected += 1;
        }
    }

    /// ←: close an open folder, otherwise go to the folder the row is in.
    fn collapse_or_leave(&mut self) {
        let parent = match self.selected_row() {
            Some(TreeRow::Folder { path, .. }) if !self.collapsed.contains(path) => {
                let path = path.clone();
                self.set_collapsed(&path, true);
                return;
            }
            Some(TreeRow::Folder { path, .. }) => folder_parent(path).map(str::to_owned),
            Some(TreeRow::Workspace { name, .. }) => self
                .config
                .workspaces
                .get(name)
                .and_then(|ws| ws.folder.clone()),
            None => None,
        };
        if let Some(parent) = parent {
            self.select(&SidebarItem::Folder(parent));
        }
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
        let last = self.tree.len();
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.selected = (self.selected + 1).min(last),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = last,
            KeyCode::Enter | KeyCode::Char(' ') => self.activate_sidebar(),
            KeyCode::Right if self.selected_folder().is_some() => self.expand_or_enter(),
            KeyCode::Left => self.collapse_or_leave(),
            KeyCode::Char('a' | '+' | 'n') => self.open_new_workspace(),
            KeyCode::Char('q') => self.request_quit(),
            KeyCode::Esc | KeyCode::Tab | KeyCode::Right if !self.tabs.is_empty() => {
                self.focus_terminal(now);
            }
            _ => {}
        }
    }

    /// Enter on a sidebar row: the form, open/close a folder, or a workspace's Open menu.
    fn activate_sidebar(&mut self) {
        match self.selected_item() {
            SidebarItem::Button => self.open_new_workspace(),
            SidebarItem::Folder(path) => self.toggle_folder(&path),
            SidebarItem::Workspace(name) => match self.workspace_target(&name) {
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
            KeyCode::Char(',') => self.open_rename(),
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
            Popup::Message(_) => {
                if matches!(key.code, KeyCode::Enter | KeyCode::Esc) {
                    self.popup = None;
                }
            }
            Popup::Confirm(confirm) => {
                // The Enter that picked it from the list isn't an answer to this one.
                let enter_is_yes = !matches!(confirm, Confirm::Resume { .. });
                match key.code {
                    KeyCode::Char('y' | 'Y') => self.confirmed(now),
                    KeyCode::Enter if enter_is_yes => self.confirmed(now),
                    KeyCode::Char('n' | 'N') | KeyCode::Esc => self.popup = None,
                    _ => {}
                }
            }
            Popup::Resume(list) => match key.code {
                KeyCode::Esc => self.popup = None,
                _ => list.key(key),
            },
            Popup::NewWorkspace(form) => match form.handle(key) {
                FormAction::None => {}
                FormAction::Cancel => self.popup = None,
                FormAction::Submit => self.submit_new_workspace(),
            },
            Popup::Rename { id, input, initial } => match key.code {
                KeyCode::Esc => self.popup = None,
                KeyCode::Enter => {
                    let (id, changed) = (*id, input.value() != initial.as_str());
                    let name = clean_name(input.value());
                    self.popup = None;
                    if let Some(index) = self.tab_index(id).filter(|_| changed) {
                        self.tabs[index].name = name;
                    }
                }
                _ => {
                    input.handle(key);
                }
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

    /// The user said yes.
    fn confirmed(&mut self, now: Instant) {
        let Some(Popup::Confirm(confirm)) = self.popup.take() else {
            return;
        };
        match confirm {
            Confirm::Quit => self.quit = true,
            Confirm::CloseTab(id) => {
                if let Some(index) = self.tab_index(id) {
                    self.close_tab(index);
                }
            }
            Confirm::Resume { target, found } => self.resume(target, *found, now),
        }
    }

    /// Start what's selected in the Open menu.
    fn pick_open(&mut self, now: Instant) {
        if let Some(Popup::Open { target, menu }) = self.popup.take() {
            match menu.items[menu.selected].value.clone() {
                OpenItem::Start(launch) => self.launch(target, launch, now),
                OpenItem::Resume => self.open_resume(target),
            }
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
        let values = form.values();
        let name = values.name;
        let options = WorkspaceOptions {
            dir: values.dir,
            folder: values.folder,
            icon: values.icon,
            color: values.color,
            ..WorkspaceOptions::default()
        };
        let result = workspaces::create(&self.paths, &name, options);
        match result {
            Ok(created) => {
                self.popup = None;
                // Open the folders it went in, so the new workspace shows.
                if let Some(folder) = &created.workspace.folder {
                    for path in folder_and_ancestors(folder) {
                        self.collapsed.remove(path);
                    }
                }
                self.reload();
                self.select(&SidebarItem::Workspace(name.clone()));
                self.focus = Focus::Sidebar;
                let mut text = format!("Saved workspace {}", created.workspace.label(&name));
                if let Some(folder) = &created.workspace.folder {
                    text.push_str(&format!(" in {folder}/"));
                }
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
                    (self.selected as isize + wheel).clamp(0, self.tree.len() as isize) as usize;
                self.dirty = true;
            } else if click {
                let rows = layout::sidebar_rows(sidebar, self.tree.len(), self.selected);
                self.focus = Focus::Sidebar;
                if rows.button.contains(at) {
                    self.selected = 0;
                    self.open_new_workspace();
                } else if let Some((_, index)) = rows.items.iter().find(|(row, _)| row.contains(at))
                {
                    // A folder opens or closes; a workspace shows its Open menu.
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
        if let Some(Popup::Resume(list)) = &mut self.popup {
            let (at, shown) = (Position::new(x, y), layout::resume_box(area, list.selected));
            if wheel != 0 {
                list.step(wheel);
            } else if click && shown.switch.contains(at) {
                list.toggle();
            } else if click && shown.rows.contains(at) {
                list.pick(shown.first + usize::from(y - shown.rows.y));
            }
            self.dirty = true;
            return;
        }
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
        if let Some(Popup::Rename { input, .. }) = &mut self.popup {
            input.insert_str(text);
            return;
        }
        if let Some(Popup::NewWorkspace(form)) = &mut self.popup {
            form.paste(text);
            return;
        }
        if let Some(Popup::Resume(list)) = &mut self.popup {
            list.paste(text);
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

    /// The new-workspace form: in the active tab's folder on disk, and in the
    /// tree folder of the selected sidebar row.
    fn open_new_workspace(&mut self) {
        let dir = self
            .active_tab()
            .map_or_else(|| self.paths.cwd.clone(), |tab| tab.target.dir.clone());
        let folder = match self.selected_item() {
            SidebarItem::Button => None,
            SidebarItem::Folder(path) => Some(path),
            SidebarItem::Workspace(name) => self
                .config
                .workspaces
                .get(&name)
                .and_then(|ws| ws.folder.clone()),
        };
        let choices = folders::tree(&self.config, &State::default(), &BTreeSet::new())
            .into_iter()
            .filter_map(|row| match row {
                TreeRow::Folder { path, .. } => Some(path),
                TreeRow::Workspace { .. } => None,
            })
            .collect();
        let form = WorkspaceForm::new(&dir).in_folder(folder.as_deref(), choices);
        self.popup = Some(Popup::NewWorkspace(form));
        self.dirty = true;
    }

    /// Ask for a new name for the active tab, starting from the current one.
    fn open_rename(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            let initial = tab.title();
            self.popup = Some(Popup::Rename {
                id: tab.id,
                input: TextInput::new(&initial),
                initial,
            });
        }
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
        // One that was resumed goes on again, and doesn't begin a new conversation.
        let saved = tab.saved.clone();
        let id = self.next_id;
        match self.spawn(id, &target, &launch, saved.as_ref()) {
            Ok(session) => {
                self.next_id += 1;
                let tab = &mut self.tabs[index];
                tab.id = id;
                tab.session = session;
                tab.exit = None;
                tab.scroll = 0;
                tab.shown_title = 0;
                tab.tracker = Tracker::default();
                tab.tracker.seen(now, 0);
                self.dirty = true;
            }
            Err(err) => self.not_started(&err, saved.is_some()),
        }
    }

    /// Say why nothing was started. What is missing to resume a saved session
    /// has a path in it, or a command for each of several profiles.
    fn not_started(&mut self, err: &anyhow::Error, resuming: bool) {
        let text = format!("{err:#}");
        if resuming {
            self.popup = Some(Popup::Message(text));
        } else {
            self.note(text, Tone::Bad);
        }
    }

    /// Open a new tab running `launch` in `target`.
    pub fn launch(&mut self, target: Target, launch: Launch, now: Instant) {
        self.open_tab(target, launch, None, now);
    }

    /// The same, going on with `saved` if there is one.
    fn open_tab(
        &mut self,
        target: Target,
        launch: Launch,
        saved: Option<SavedSession>,
        now: Instant,
    ) {
        let id = self.next_id;
        match self.spawn(id, &target, &launch, saved.as_ref()) {
            Ok(session) => {
                self.next_id += 1;
                if let Some(name) = &target.workspace {
                    workspaces::mark_used(&self.paths, name);
                    self.reload();
                }
                self.add_tab(id, target, launch, session, now);
                if let Some(tab) = self.tabs.last_mut() {
                    tab.saved = saved;
                }
            }
            Err(err) => self.not_started(&err, saved.is_some()),
        }
    }

    /// Resume…: list the saved sessions, those of `target`'s directory first.
    fn open_resume(&mut self, target: Target) {
        let id = self.next_id;
        self.next_id += 1;
        let tx = self.tx.clone();
        let tell = move |answer| {
            let _ = tx.send(Msg::Resume(id, answer));
        };
        match ResumeList::open(id, self.paths.clone(), target, tell) {
            Ok(list) => self.popup = Some(Popup::Resume(list)),
            Err(err) => self.note(
                format!("couldn't list the saved sessions: {err}"),
                Tone::Bad,
            ),
        }
    }

    fn on_resume(&mut self, id: u64, answer: Answer, now: Instant) {
        let list = match &mut self.popup {
            Some(Popup::Resume(list)) if list.id == id => list,
            _ => return, // it was closed meanwhile
        };
        self.dirty = true;
        match answer {
            Answer::Found { number, page } => list.found(number, page),
            Answer::Refused(why) => self.popup = Some(Popup::Message(why)),
            Answer::Ready(found) => {
                let from = list.target.clone();
                self.popup = None;
                let target = self.target_in(&found.dir, from);
                if found.may_be_running {
                    self.popup = Some(Popup::Confirm(Confirm::Resume { target, found }));
                } else {
                    self.resume(target, *found, now);
                }
            }
        }
    }

    fn resume(&mut self, target: Target, found: Resumable, now: Instant) {
        self.open_tab(target, found.launch, Some(found.session), now);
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
            saved: None,
            session,
            exit: None,
            tracker,
            scroll: 0,
            name: None,
            shown: Activity::Seen,
            shown_title: 0,
        });
        let index = self.tabs.len() - 1;
        self.switch_to(index, now);
    }

    fn spawn(
        &self,
        id: u64,
        target: &Target,
        launch: &Launch,
        saved: Option<&SavedSession>,
    ) -> Result<Session> {
        let workspace = target.workspace.as_deref();
        let spec = match saved {
            Some(saved) => launcher::resume_session_spec(&self.paths, workspace, saved)?,
            None => {
                launcher::session_spec(&self.paths, &self.config, &target.dir, workspace, launch)?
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

    /// What a session in `dir` belongs to: `from` if that is its directory, as
    /// several workspaces can have the same one. Else the workspace saved for
    /// it, or just the directory.
    fn target_in(&self, dir: &Path, from: Target) -> Target {
        let same = |other: &Path| comparable_as_is(other) == comparable_as_is(dir);
        if same(&from.dir) {
            return from;
        }
        let workspace = self.recent.iter().find(|name| {
            let workspace = self.config.workspaces.get(*name);
            workspace.is_some_and(|ws| same(&ws.dir))
        });
        workspace
            .and_then(|name| self.workspace_target(name))
            .unwrap_or_else(|| Self::folder_target(dir.to_path_buf()))
    }

    pub fn current_folder_target(&self) -> Target {
        Self::folder_target(self.paths.cwd.clone())
    }

    fn folder_target(dir: PathBuf) -> Target {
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

    /// The Open menu: a shell, each CLI, each profile, each command saved in
    /// the workspace, then Resume….
    pub fn open_menu(&self, target: Target) -> Popup {
        let shell = workspaces::shell_program(&self.config, &self.paths)
            .ok()
            .and_then(|path| path.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let start = |launch, text: String| MenuItem::new(OpenItem::Start(launch), text);
        let mut items = vec![start(Launch::Shell, "Shell".to_owned()).detail(shell)];
        let installed = |tool: ToolId| self.tools.iter().any(|(id, found)| *id == tool && *found);
        for (tool, found) in &self.tools {
            let adapter = adapters::get(*tool);
            items.push(
                start(
                    Launch::Tool {
                        tool: *tool,
                        profile: None,
                    },
                    adapter.display_name().to_owned(),
                )
                .detail(if *found { "" } else { "not installed" })
                .enabled(*found),
            );
        }
        for (name, profile) in &self.config.profiles {
            let found = installed(profile.tool);
            items.push(
                start(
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
        let workspace = target.workspace.as_deref();
        let workspace = workspace.and_then(|name| self.config.workspaces.get(name));
        for (name, line) in workspace.iter().flat_map(|ws| &ws.commands) {
            let launch = Launch::Command { name: name.clone() };
            items.push(start(launch, name.clone()).detail_from_start(line.clone()));
        }
        items.push(MenuItem::new(OpenItem::Resume, "Resume…").detail("a saved session"));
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
/// The longest tab name the user can give, in characters.
pub const NAME_MAX: usize = 80;

/// A program's own title, shortened for a tab: paths to programs become their
/// names and runs of spaces one space, so `C:\WINDOWS\system32\cmd.exe - ping  x`
/// reads `cmd - ping x`. Same rules as `tidyTitle` in desktop/ui/app.js.
pub fn tidy_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut rest = title;
    while let Some((start, stem, end)) = find_exe_path(rest) {
        out.push_str(&rest[..start]);
        out.push_str(stem);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `title` is only the path of a program, which is what Windows calls
/// one that sets no title.
fn is_exe_path(title: &str) -> bool {
    matches!(find_exe_path(title), Some((0, _, end)) if end == title.len())
}

/// The first `X:\...\name.exe` in `text`: where it starts, `name`, and where it ends.
fn find_exe_path(text: &str) -> Option<(usize, &str, usize)> {
    let bytes = text.as_bytes();
    let alnum = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_alphanumeric);
    let sep = |b: u8| b == b'\\' || b == b'/';
    let mut from = 0;
    while from + 3 <= bytes.len() {
        let start = from;
        from += 1;
        let drive =
            bytes[start].is_ascii_alphabetic() && bytes[start + 1] == b':' && sep(bytes[start + 2]);
        if !drive || (start > 0 && alnum(start - 1)) {
            continue;
        }
        // Walk the path to the first ".exe" that ends a name; stop where a path can't go.
        let mut name = start + 3;
        let mut i = name;
        while i < bytes.len() && !b":*?\"<>|".contains(&bytes[i]) && !bytes[i].is_ascii_control() {
            if sep(bytes[i]) {
                name = i + 1;
            } else if i > name
                && bytes[i] == b'.'
                && bytes[i + 1..].len() >= 3
                && bytes[i + 1..i + 4].eq_ignore_ascii_case(b"exe")
                && !alnum(i + 4)
            {
                return Some((start, &text[name..i], i + 4));
            }
            i += 1;
        }
    }
    None
}

/// A tab name as typed: no control characters, single spaces, at most [`NAME_MAX`]
/// characters. `None` when nothing is left, which means "name it automatically".
pub fn clean_name(text: &str) -> Option<String> {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect();
    let name: String = words.join(" ").chars().take(NAME_MAX).collect();
    let name = name.trim_end().to_owned();
    (!name.is_empty()).then_some(name)
}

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
    use crate::paths::strip_verbatim;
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
        // Under its real name, as a CLI saves the directory it was started in. The
        // usual one may be a short one (`C:\Users\RUNNER~1`) or a link (macOS).
        let real = std::env::temp_dir().canonicalize().unwrap();
        let tmp = tempfile::tempdir_in(strip_verbatim(real)).unwrap();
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
                    ..WorkspaceOptions::default()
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
        assert_eq!(menu.items[0].value, OpenItem::Start(Launch::Shell));
        // Paths::under has an empty PATH: every CLI shows as not installed.
        let (resume, clis) = menu.items[1..].split_last().unwrap();
        assert!(!clis.is_empty() && clis.iter().all(|item| !item.enabled));
        assert_eq!(resume.value, OpenItem::Resume);
        assert!(resume.enabled);
        press(&mut app, KeyCode::Esc);
        assert!(app.popup.is_none());
    }

    /// Save commands in `workspace`, as `cliws ws set` does from outside, and
    /// notice it.
    fn change_commands(app: &mut App, workspace: &str, remove: &[&str], save: &[(&str, &str)]) {
        let options = workspaces::SetOptions {
            remove_commands: remove.iter().map(|name| (*name).to_owned()).collect(),
            commands: save
                .iter()
                .map(|(name, line)| ((*name).to_owned(), (*line).to_owned()))
                .collect(),
            ..workspaces::SetOptions::default()
        };
        workspaces::update(&app.paths, workspace, options).unwrap();
        app.reload();
    }

    /// Open the menu of `workspace` with the keys. Returns what it shows:
    /// each item, its text and the dim text after it.
    fn menu_of(app: &mut App, workspace: &str) -> Vec<(OpenItem, String, String)> {
        select(app, SidebarItem::Workspace(workspace.into()));
        app.focus = Focus::Sidebar;
        press(app, KeyCode::Enter);
        shown_menu(app)
    }

    fn shown_menu(app: &App) -> Vec<(OpenItem, String, String)> {
        let Some(Popup::Open { menu, .. }) = &app.popup else {
            panic!("expected the open menu");
        };
        menu.items
            .iter()
            .map(|item| (item.value.clone(), item.text.clone(), item.detail.clone()))
            .collect()
    }

    fn command_item(name: &str, line: &str) -> (OpenItem, String, String) {
        let launch = Launch::Command { name: name.into() };
        (OpenItem::Start(launch), name.into(), line.into())
    }

    fn has_a_command(menu: &[(OpenItem, String, String)]) -> bool {
        menu.iter()
            .any(|(item, ..)| matches!(item, OpenItem::Start(Launch::Command { .. })))
    }

    #[test]
    fn the_commands_of_a_workspace_are_in_its_menu_after_the_clis() {
        let (_tmp, mut app, _rx) = app_with_workspaces(&["docs", "shop"]);
        let mut config = Config::load(&app.paths.config_file()).unwrap();
        let profile = crate::config::Profile::new(ToolId::Claude);
        config.profiles.insert("work".into(), profile);
        fs::write(app.paths.config_file(), toml::to_string(&config).unwrap()).unwrap();
        let saved = [("test", "npm test -- --watch"), ("dev", "npm run dev")];
        change_commands(&mut app, "shop", &[], &saved);

        let menu = menu_of(&mut app, "shop");
        let [.., profile, first, second, resume] = &menu[..] else {
            panic!("{menu:?}");
        };
        assert_eq!(profile.1, "Claude Code · profile work");
        assert_eq!(*first, command_item("dev", "npm run dev"));
        assert_eq!(*second, command_item("test", "npm test -- --watch"));
        assert_eq!(resume.0, OpenItem::Resume);
        press(&mut app, KeyCode::Esc);
        assert!(app.tabs.is_empty(), "looking at them starts nothing");

        // They are of one workspace: not of another, nor of just a directory.
        assert!(!has_a_command(&menu_of(&mut app, "docs")));
        let target = app.current_folder_target();
        app.popup = Some(app.open_menu(target));
        assert!(!has_a_command(&shown_menu(&app)));
    }

    #[test]
    fn a_command_that_was_removed_meanwhile_says_so_and_starts_nothing() {
        let (_tmp, mut app, _rx) = app_with_workspaces(&["shop"]);
        change_commands(&mut app, "shop", &[], &[("dev", "npm run dev")]);
        assert!(has_a_command(&menu_of(&mut app, "shop")));
        change_commands(&mut app, "shop", &["dev"], &[]);
        press(&mut app, KeyCode::Up); // Resume…
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Enter);
        assert!(app.popup.is_none() && app.tabs.is_empty());
        let note = &app.note.as_ref().expect("a message").text;
        assert!(note.contains("has no command \"dev\""), "{note}");
    }

    #[test]
    fn a_command_with_an_escape_code_in_it_never_gets_into_the_menu() {
        let (_tmp, mut app, _rx) = app_with_workspaces(&["shop"]);
        change_commands(&mut app, "shop", &[], &[("dev", "npm run dev")]);
        let config = fs::read_to_string(app.paths.config_file()).unwrap();
        let by_hand = config.replace("npm run dev", r"npm\u001b[2J run dev");
        assert_ne!(by_hand, config);
        fs::write(app.paths.config_file(), by_hand).unwrap();
        app.reload();
        let note = &app.note.as_ref().expect("a message").text;
        assert!(note.contains("without control characters"), "{note}");
        let menu = menu_of(&mut app, "shop");
        assert!(menu.contains(&command_item("dev", "npm run dev")));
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

    /// Save a conversation as Claude Code does, in `cwd`, `minutes` ago.
    fn saved_by_claude(app: &App, id: &str, cwd: &Path, title: &str, minutes: u64) {
        saved_in(&app.paths.in_home(".claude"), id, cwd, title, minutes);
    }

    fn saved_in(config_dir: &Path, id: &str, cwd: &Path, title: &str, minutes: u64) {
        let project = config_dir.join("projects/-somewhere");
        fs::create_dir_all(&project).unwrap();
        let lines = [
            serde_json::json!({"type": "user", "cwd": cwd, "message": {"content": "hi"}}),
            serde_json::json!({"type": "ai-title", "aiTitle": title}),
        ];
        let file = project.join(format!("{id}.jsonl"));
        fs::write(&file, lines.map(|line| format!("{line}\n")).concat()).unwrap();
        let at = SystemTime::now() - Duration::from_secs(60 * minutes);
        let file = fs::File::options().write(true).open(file).unwrap();
        file.set_modified(at).unwrap();
    }

    /// Resume… in the menu of `workspace`, as a user gets there.
    fn open_resume(app: &mut App, workspace: &str) {
        select(app, SidebarItem::Workspace(workspace.into()));
        app.focus = Focus::Sidebar;
        press(app, KeyCode::Enter);
        press(app, KeyCode::Up); // the last one
        press(app, KeyCode::Enter);
        assert!(matches!(app.popup, Some(Popup::Resume(_))), "no list");
    }

    /// Hand over what the list's thread says until `done`.
    fn settle(app: &mut App, rx: &mpsc::Receiver<Msg>, done: impl Fn(&App) -> bool) {
        while !done(app) {
            let answer = rx.recv_timeout(Duration::from_secs(20)).expect("an answer");
            app.handle(answer, Instant::now());
        }
    }

    /// Wait for the list, and return its titles.
    fn listed(app: &mut App, rx: &mpsc::Receiver<Msg>) -> Vec<String> {
        if let Some(Popup::Resume(list)) = &mut app.popup {
            list.page = None;
        }
        let page = |app: &App| match &app.popup {
            Some(Popup::Resume(list)) => list.page.clone(),
            _ => panic!("the list was closed"),
        };
        settle(app, rx, |app| page(app).is_some());
        let items = page(app).unwrap().items;
        items.into_iter().map(|item| item.title).collect()
    }

    /// Pick the selected one, and return what it says instead of starting it.
    fn refusal(app: &mut App, rx: &mpsc::Receiver<Msg>) -> String {
        press(app, KeyCode::Enter);
        settle(app, rx, |app| !matches!(app.popup, Some(Popup::Resume(_))));
        assert!(app.tabs.is_empty(), "nothing is started");
        match &app.popup {
            Some(Popup::Message(text)) => text.clone(),
            _ => panic!("expected a message"),
        }
    }

    #[test]
    fn resume_lists_the_saved_sessions_of_the_workspace_then_of_every_directory() {
        let (tmp, mut app, rx) = app_with_workspaces(&["shop", "docs"]);
        let (shop, docs) = (tmp.path().join("shop"), tmp.path().join("docs"));
        saved_by_claude(&app, "1", &shop, "Fix the login test", 180);
        saved_by_claude(&app, "2", &shop.join("api"), "Sửa trang Đà Nẵng", 20);
        saved_by_claude(&app, "3", &docs, "Write the guide", 10);

        open_resume(&mut app, "shop");
        let shops = ["Sửa trang Đà Nẵng", "Fix the login test"];
        assert_eq!(
            listed(&mut app, &rx),
            shops,
            "the latest first, none of docs"
        );
        press(&mut app, KeyCode::Tab);
        let all = ["Write the guide", shops[0], shops[1]];
        assert_eq!(listed(&mut app, &rx), all);
        for c in "da nang".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        settle(&mut app, &rx, |app| match &app.popup {
            Some(Popup::Resume(list)) => list.page.as_ref().is_some_and(|p| p.items.len() == 1),
            _ => false,
        });
        press(&mut app, KeyCode::Esc);
        assert!(app.popup.is_none());

        // What its thread still says is for nobody, not for the next list either.
        let late = Msg::Resume(app.next_id - 1, Answer::Refused("too late".into()));
        open_resume(&mut app, "docs");
        app.handle(late, Instant::now());
        assert_eq!(listed(&mut app, &rx), ["Write the guide"]);
    }

    #[test]
    fn the_mouse_picks_switches_and_scrolls_in_the_list() {
        let (tmp, mut app, rx) = app_with_workspaces(&["shop"]);
        let shop = tmp.path().join("shop");
        saved_by_claude(&app, "1", &shop, "One", 1);
        saved_by_claude(&app, "2", &shop, "Two", 2);
        open_resume(&mut app, "shop");
        listed(&mut app, &rx);
        let shown = layout::resume_box(Rect::new(0, 0, app.size.0, app.size.1), 0);
        let mouse = |app: &mut App, kind, row| {
            let event = MouseEvent {
                kind,
                column: shown.rows.x + 5,
                row,
                modifiers: KeyModifiers::NONE,
            };
            app.on_mouse(event, Instant::now());
        };
        let list = |app: &App| match &app.popup {
            Some(Popup::Resume(list)) => (list.selected, list.everywhere, list.checking),
            _ => panic!("no list"),
        };
        mouse(&mut app, MouseEventKind::ScrollDown, shown.rows.y);
        assert_eq!(list(&app), (1, false, false));
        let click = MouseEventKind::Down(MouseButton::Left);
        mouse(&mut app, click, shown.switch.y);
        assert_eq!(list(&app), (1, true, false));
        listed(&mut app, &rx);
        mouse(&mut app, click, shown.rows.y + 2);
        assert_eq!(list(&app), (0, true, false), "there is nothing in that row");
        mouse(&mut app, click, shown.rows.y + 1);
        assert_eq!(list(&app), (1, true, true));
    }

    #[test]
    fn resuming_says_what_is_missing_and_starts_nothing() {
        let (tmp, mut app, rx) = app_with_workspaces(&["shop"]);
        let shop = tmp.path().join("shop");
        saved_by_claude(
            &app,
            "1",
            &shop.join("gone"),
            "Of a directory that is gone",
            5,
        );
        saved_by_claude(&app, "2", &shop, "Fix the login test", 180);

        open_resume(&mut app, "shop");
        listed(&mut app, &rx);
        let text = refusal(&mut app, &rx);
        assert!(
            text.contains("isn't there anymore") && text.contains("gone"),
            "{text}"
        );
        press(&mut app, KeyCode::Char('x'));
        assert!(app.popup.is_some(), "only Enter and Esc close it");
        press(&mut app, KeyCode::Esc);
        assert!(app.popup.is_none());

        open_resume(&mut app, "shop");
        listed(&mut app, &rx);
        press(&mut app, KeyCode::Down);
        let text = refusal(&mut app, &rx);
        assert!(text.contains("claude isn't installed"), "{text}");

        // Without the config, one of a profile would look like nobody's.
        fs::write(app.paths.config_file(), "[profiles.work\n").unwrap();
        press(&mut app, KeyCode::Enter);
        open_resume(&mut app, "shop");
        settle(&mut app, &rx, |app| {
            matches!(app.popup, Some(Popup::Message(_)))
        });
    }

    #[test]
    fn one_that_several_profiles_share_shows_the_command_for_each() {
        let (tmp, mut app, rx) = app_with_workspaces(&["shop"]);
        let config_dir = tmp.path().join("claude-work");
        saved_in(
            &config_dir,
            "7d1f",
            &tmp.path().join("shop"),
            "Fix the login test",
            5,
        );
        for name in ["home", "work"] {
            let mut config = Config::load(&app.paths.config_file()).unwrap();
            let mut profile = crate::config::Profile::new(ToolId::Claude);
            profile.config_dir = Some(config_dir.clone());
            config.profiles.insert(name.into(), profile);
            fs::write(app.paths.config_file(), toml::to_string(&config).unwrap()).unwrap();
        }
        app.reload();
        open_resume(&mut app, "shop");
        assert_eq!(listed(&mut app, &rx), ["Fix the login test"]);
        let text = refusal(&mut app, &rx);
        for name in ["home", "work"] {
            let command = format!("cliws run claude -p {name} -- --resume 7d1f");
            assert!(text.contains(&command), "{text}");
        }
    }

    /// What the list's thread says of one in `dir` that something just wrote to.
    fn may_be_running(dir: &Path) -> Answer {
        let session = SavedSession {
            tool: ToolId::Claude,
            id: "7d1f".into(),
            name: Some("Fix the login test".into()),
            prompt: None,
            dir: Some(dir.to_path_buf()),
            used: 0,
            changed: 0,
            starts: Vec::new(),
        };
        let found = Resumable {
            session,
            launch: Launch::Tool {
                tool: ToolId::Claude,
                profile: None,
            },
            dir: dir.to_path_buf(),
            may_be_running: true,
        };
        Answer::Ready(Box::new(found))
    }

    #[test]
    fn one_that_may_still_be_running_is_only_resumed_after_a_clear_yes() {
        let (tmp, mut app, _rx) = app_with_workspaces(&["shop"]);
        let ask = |app: &mut App| {
            open_resume(app, "shop");
            let answer = may_be_running(&tmp.path().join("shop"));
            app.handle(Msg::Resume(app.next_id - 1, answer), Instant::now());
        };
        let asks = |app: &App| matches!(app.popup, Some(Popup::Confirm(Confirm::Resume { .. })));
        ask(&mut app);
        assert!(asks(&app));
        press(&mut app, KeyCode::Enter);
        assert!(asks(&app), "the Enter that picked it can come twice");
        press(&mut app, KeyCode::Char('n'));
        assert!(app.popup.is_none());

        ask(&mut app);
        press(&mut app, KeyCode::Char('y'));
        let Some(Popup::Message(text)) = &app.popup else {
            panic!("it is started now, and there is no claude here");
        };
        assert!(text.contains("claude isn't installed"), "{text}");
    }

    #[test]
    fn a_resumed_session_belongs_to_the_workspace_of_its_directory() {
        let (tmp, app, _rx) = app_with_workspaces(&["shop", "docs"]);
        let in_shop = app.workspace_target("shop").unwrap();
        let twin = Target {
            name: "twin".into(),
            workspace: Some("twin".into()),
            ..in_shop.clone()
        };
        let name = |dir: &str, from: &Target| {
            let target = app.target_in(&tmp.path().join(dir), from.clone());
            (target.workspace, target.name)
        };
        let workspace = |name: &str| (Some(name.to_owned()), name.to_owned());
        assert_eq!(name("shop", &in_shop), workspace("shop"));
        assert_eq!(
            name("shop", &twin),
            workspace("twin"),
            "it was picked there"
        );
        assert_eq!(name("docs", &in_shop), workspace("docs"));
        assert_eq!(name("shop/api", &in_shop), (None, "api".to_owned()));
        if cfg!(windows) {
            // As Gemini CLI saves it.
            assert_eq!(name("DOCS", &in_shop), workspace("docs"));
        }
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
    fn program_titles_are_tidied_for_tabs() {
        let cases = [
            (r"C:\WINDOWS\system32\cmd.exe", "cmd"),
            (
                r"C:\WINDOWS\system32\cmd.exe - ping  -n 4 127.0.0.1",
                "cmd - ping -n 4 127.0.0.1",
            ),
            (
                r"Administrator: C:\Program Files\PowerShell\7\pwsh.exe",
                "Administrator: pwsh",
            ),
            ("C:/Tools/My App/run.EXE -x", "run -x"),
            (r"C:\a.exe and D:\b\c.exe", "a and c"),
            ("\u{2733} Fix the tests", "\u{2733} Fix the tests"),
            ("  \u{2810}  Working  ", "\u{2810} Working"),
            // Not a path to a program: left alone.
            (r"D:\code\api", r"D:\code\api"),
            ("notes.exe", "notes.exe"),
            (r"xC:\a\b.exe", r"xC:\a\b.exe"),
            (r"C:\a\b.exec", r"C:\a\b.exec"),
            (r"C:\a\.exe", r"C:\a\.exe"),
            ("", ""),
        ];
        for (raw, tidy) in cases {
            assert_eq!(tidy_title(raw), tidy, "{raw:?}");
        }
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  dev   server\t"), Some("dev server".into()));
        assert_eq!(clean_name("a\x1b[31mb"), Some("a [31mb".into()));
        assert_eq!(clean_name(" \t "), None);
        let long = clean_name(&"\u{1F680}".repeat(NAME_MAX + 5)).unwrap();
        assert_eq!(long.chars().count(), NAME_MAX);
    }

    #[test]
    fn tabs_are_named_after_their_program_until_renamed() {
        let (_tmp, mut app, _rx) = app_with_workspaces(&["api"]);
        detached_tab(&mut app, "api");
        let id = app.tabs[0].id;
        assert_eq!(app.tabs[0].title(), "api: shell");
        app.handle(
            Msg::Output(id, b"\x1b]2;C:\\WINDOWS\\system32\\cmd.exe\x07".to_vec()),
            Instant::now(),
        );
        assert_eq!(app.tabs[0].title(), "api: cmd");

        // Prefix , opens the box with the current name; Enter on it unchanged keeps
        // the tab automatic.
        prefix(&mut app);
        press(&mut app, KeyCode::Char(','));
        assert!(
            matches!(&app.popup, Some(Popup::Rename { input, .. }) if input.value() == "api: cmd")
        );
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.tabs[0].name, None);

        // Typed (and pasted) text becomes the name, and stays when the program's title changes.
        prefix(&mut app);
        press(&mut app, KeyCode::Char(','));
        app.on_key(
            KeyEvent::new_with_kind(
                KeyCode::Char('u'),
                KeyModifiers::CONTROL,
                KeyEventKind::Press,
            ),
            Instant::now(),
        );
        for c in "dev".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        app.paste("  server\r\n");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.tabs[0].title(), "dev server");
        app.handle(
            Msg::Output(id, b"\x1b]2;other\x07".to_vec()),
            Instant::now(),
        );
        assert_eq!(app.tabs[0].title(), "dev server");

        // Esc cancels; an empty name goes back to the automatic one.
        prefix(&mut app);
        press(&mut app, KeyCode::Char(','));
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.tabs[0].title(), "dev server");
        prefix(&mut app);
        press(&mut app, KeyCode::Char(','));
        app.on_key(
            KeyEvent::new_with_kind(
                KeyCode::Char('u'),
                KeyModifiers::CONTROL,
                KeyEventKind::Press,
            ),
            Instant::now(),
        );
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.tabs[0].title(), "api: other");
    }

    #[test]
    fn a_tab_with_a_command_is_named_after_it() {
        let (_tmp, mut app, _rx) = app_with_workspaces(&["shop"]);
        let target = app.workspace_target("shop").unwrap();
        let session = Session::detached(app.term_size());
        let launch = Launch::Command { name: "dev".into() };
        app.add_tab(1, target, launch, session, Instant::now());
        let title = |app: &mut App, title: &str| {
            let title = format!("\x1b]0;{title}\x07").into_bytes();
            app.handle(Msg::Output(1, title), Instant::now());
            app.tabs[0].title()
        };
        assert_eq!(app.tabs[0].title(), "shop: dev");
        // What Windows calls a program that sets no title: the shell's path.
        let shell = r"C:\WINDOWS\system32\cmd.exe";
        assert_eq!(title(&mut app, shell), "shop: dev");
        // A title that says something wins, as in every other tab.
        let busy = format!("{shell} - npm  run dev");
        assert_eq!(title(&mut app, &busy), "shop: cmd - npm run dev");
        assert_eq!(title(&mut app, "vite"), "shop: vite");
    }

    #[test]
    fn a_background_title_change_redraws() {
        let (_tmp, mut app, _rx) = app_with_workspaces(&["api", "docs"]);
        detached_tab(&mut app, "api");
        detached_tab(&mut app, "docs");
        let background = app.tabs[0].id;
        let now = Instant::now();
        app.handle(Msg::Output(background, b"x".to_vec()), now);
        app.dirty = false;
        // More output with the badge unchanged: nothing to redraw.
        app.handle(Msg::Output(background, b"y".to_vec()), now);
        assert!(!app.dirty);
        app.handle(Msg::Output(background, b"\x1b]0;busy\x07".to_vec()), now);
        assert!(app.dirty);
    }

    /// Workspaces in folders, used in the order given: the first is the most recent.
    fn app_with_tree(
        items: &[(&str, Option<&str>)],
    ) -> (tempfile::TempDir, App, mpsc::Receiver<Msg>) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        fs::create_dir_all(&paths.cwd).unwrap();
        for (name, folder) in items {
            workspaces::create(
                &paths,
                name,
                WorkspaceOptions {
                    folder: folder.map(str::to_owned),
                    ..WorkspaceOptions::default()
                },
            )
            .unwrap();
        }
        let mut state = State::load(&paths.state_file());
        for (i, (name, _)) in items.iter().enumerate() {
            state.touch_workspace(name, 1_000 - i as u64);
        }
        state.save(&paths.state_file()).unwrap();
        let config = Config::load(&paths.config_file()).unwrap();
        let (tx, rx) = mpsc::channel();
        (tmp, App::new(paths, config, tx, (100, 30)), rx)
    }

    /// The sidebar rows as text: `work/`, `  api`, `>` before the selection.
    fn sidebar(app: &App) -> Vec<String> {
        app.tree
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let mark = if app.selected == i + 1 { ">" } else { "" };
                let indent = "  ".repeat(row.depth());
                match row {
                    TreeRow::Folder { path, .. } => format!("{mark}{indent}{path}/"),
                    TreeRow::Workspace { name, .. } => format!("{mark}{indent}{name}"),
                }
            })
            .collect()
    }

    fn select(app: &mut App, item: SidebarItem) {
        app.select(&item);
        assert_eq!(app.selected_item(), item, "{:?}", sidebar(app));
    }

    const TREE: &[(&str, Option<&str>)] = &[
        ("api", Some("work")),
        ("loose", None),
        ("acme", Some("work/clients")),
        ("notes", Some("learning")),
    ];

    #[test]
    fn sidebar_is_the_folder_tree_starting_on_the_most_recent_workspace() {
        let (_tmp, app, _rx) = app_with_tree(TREE);
        assert_eq!(
            sidebar(&app),
            [
                "learning/",
                "  notes",
                "work/",
                "  work/clients/",
                "    acme",
                ">  api",
                "loose",
            ]
        );
        assert_eq!(app.selected_workspace(), Some("api"));
        // The flat recent list (header count, Where menu) is unchanged.
        assert_eq!(app.recent, ["api", "loose", "acme", "notes"]);
    }

    #[test]
    fn enter_space_and_clicks_open_and_close_folders() {
        let (_tmp, mut app, _rx) = app_with_tree(TREE);
        select(&mut app, SidebarItem::Folder("work".into()));
        press(&mut app, KeyCode::Enter);
        assert!(app.popup.is_none(), "a folder has no Open menu");
        assert_eq!(sidebar(&app), ["learning/", "  notes", ">work/", "loose"]);
        press(&mut app, KeyCode::Char(' '));
        assert_eq!(app.tree.len(), 7);
        assert_eq!(app.selected_folder(), Some("work"));

        // A click on a folder row selects it and opens or closes it.
        let sidebar_area = app.areas().sidebar.unwrap();
        let rows = layout::sidebar_rows(sidebar_area, app.tree.len(), app.selected);
        let (row, _) = rows.items[0];
        let click = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: row.x + 3,
            row: row.y,
            modifiers: KeyModifiers::NONE,
        };
        app.on_mouse(click, Instant::now());
        assert!(app.collapsed.contains("learning"));
        assert_eq!(app.selected_item(), SidebarItem::Folder("learning".into()));
        assert_eq!(sidebar(&app)[..2], [">learning/", "work/"]);
        app.on_mouse(click, Instant::now());
        assert!(app.collapsed.is_empty());
    }

    #[test]
    fn selection_follows_its_row_not_its_place() {
        let (tmp, mut app, _rx) = app_with_tree(TREE);
        select(&mut app, SidebarItem::Workspace("loose".into()));
        // Close a folder above it: fewer rows above, same workspace selected.
        app.set_collapsed("work", true);
        assert_eq!(sidebar(&app).last().map(String::as_str), Some(">loose"));

        // Changed from outside (`cliws ws add`): a new row above it.
        let paths = Paths::under(tmp.path());
        workspaces::create(&paths, "aaa", WorkspaceOptions::default()).unwrap();
        app.reload();
        assert_eq!(app.selected_workspace(), Some("loose"));

        // Moved into the closed folder: the folder that hides it is selected.
        workspaces::update(
            &paths,
            "loose",
            workspaces::SetOptions {
                folder: Some("work".into()),
                ..workspaces::SetOptions::default()
            },
        )
        .unwrap();
        app.reload();
        assert_eq!(app.selected_folder(), Some("work"));
        // Removed: the selection stays at the same place in the list.
        workspaces::forget(&paths, "notes").unwrap();
        select(&mut app, SidebarItem::Workspace("notes".into()));
        let place = app.selected;
        app.reload();
        assert_eq!(app.selected, place.min(app.tree.len()));
    }

    #[test]
    fn arrows_open_close_and_move_between_levels() {
        let (_tmp, mut app, _rx) = app_with_tree(TREE);
        select(&mut app, SidebarItem::Workspace("acme".into()));
        press(&mut app, KeyCode::Left);
        assert_eq!(app.selected_folder(), Some("work/clients"), "← goes up");
        press(&mut app, KeyCode::Left);
        assert!(app.collapsed.contains("work/clients"), "← closes");
        assert_eq!(app.selected_folder(), Some("work/clients"));
        press(&mut app, KeyCode::Left);
        assert_eq!(app.selected_folder(), Some("work"), "closed: ← goes up");
        press(&mut app, KeyCode::Left);
        assert!(app.collapsed.contains("work"));
        press(&mut app, KeyCode::Left);
        assert_eq!(app.selected_folder(), Some("work"), "nothing above the top");

        press(&mut app, KeyCode::Right);
        assert!(!app.collapsed.contains("work"), "→ opens");
        assert_eq!(app.selected_folder(), Some("work"));
        press(&mut app, KeyCode::Right);
        assert_eq!(
            app.selected_folder(),
            Some("work/clients"),
            "open: → goes in"
        );
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Right);
        assert_eq!(app.selected_workspace(), Some("acme"));
        // On a workspace with no tabs, → does nothing (with tabs it goes to the tab).
        press(&mut app, KeyCode::Right);
        assert_eq!(app.selected_workspace(), Some("acme"));
        assert_eq!(app.focus, Focus::Sidebar);
        // An open, empty folder has nothing to go into.
        let (_tmp2, mut empty, _rx2) = app_with_tree(&[]);
        folders::create(&empty.paths, "empty", None).unwrap();
        empty.reload();
        select(&mut empty, SidebarItem::Folder("empty".into()));
        press(&mut empty, KeyCode::Right);
        assert_eq!(empty.selected_folder(), Some("empty"));
    }

    #[test]
    fn new_workspace_form_starts_in_the_selected_folder() {
        let (tmp, mut app, _rx) = app_with_tree(TREE);
        let form_folder = |app: &App| match &app.popup {
            Some(Popup::NewWorkspace(form)) => form.folder.value().to_owned(),
            _ => panic!("expected the form"),
        };
        select(&mut app, SidebarItem::Workspace("notes".into()));
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(form_folder(&app), "learning", "the workspace's folder");
        press(&mut app, KeyCode::Esc);
        select(&mut app, SidebarItem::Workspace("loose".into()));
        press(&mut app, KeyCode::Char('a'));
        assert_eq!(form_folder(&app), "", "top level");
        press(&mut app, KeyCode::Esc);
        select(&mut app, SidebarItem::Button);
        press(&mut app, KeyCode::Enter);
        assert_eq!(form_folder(&app), "");
        press(&mut app, KeyCode::Esc);

        // The folder itself, even closed; saving opens it to show the new one.
        select(&mut app, SidebarItem::Folder("work/clients".into()));
        press(&mut app, KeyCode::Enter);
        assert!(app.collapsed.contains("work/clients"));
        press(&mut app, KeyCode::Char('a'));
        let Some(Popup::NewWorkspace(form)) = &app.popup else {
            panic!("expected the form");
        };
        assert_eq!(form.folder.value(), "work/clients");
        assert_eq!(form.folders, ["learning", "work", "work/clients"]);
        for c in "beta".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter);
        assert!(app.popup.is_none(), "saved");
        assert!(app.collapsed.is_empty());
        assert_eq!(app.selected_workspace(), Some("beta"));
        assert!(app.note.as_ref().unwrap().text.contains("in work/clients/"));
        let config = Config::load(&Paths::under(tmp.path()).config_file()).unwrap();
        assert_eq!(
            config.workspaces["beta"].folder.as_deref(),
            Some("work/clients")
        );

        // A new folder is typed in; a bad one is an error in the form.
        press(&mut app, KeyCode::Char('a'));
        for c in "gamma".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        for _ in 0..4 {
            press(&mut app, KeyCode::Tab);
        }
        app.on_key(
            KeyEvent::new_with_kind(
                KeyCode::Char('u'),
                KeyModifiers::CONTROL,
                KeyEventKind::Press,
            ),
            Instant::now(),
        );
        for c in "side/..".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter);
        let Some(Popup::NewWorkspace(form)) = &app.popup else {
            panic!("form should stay open");
        };
        assert!(form.error.is_some());
        for _ in 0..2 {
            press(&mut app, KeyCode::Backspace);
        }
        for c in "web".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter);
        assert!(app.popup.is_none());
        assert_eq!(app.selected_workspace(), Some("gamma"));
        assert!(app.tree.contains(&TreeRow::Folder {
            path: "side/web".into(),
            depth: 1
        }));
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
