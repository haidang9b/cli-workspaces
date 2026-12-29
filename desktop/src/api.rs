//! Commands the window can call. Everything goes through the same library
//! code as the `cliws` CLI, so the window and the CLI always agree.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use cli_workspaces::adapters::{self, ToolId};
use cli_workspaces::clipboard::Clipboard;
use cli_workspaces::config::{
    self, Appearance, Backdrop, CommandProblems, Config, DEFAULT_OPACITY, MIN_OPACITY, folder_name,
    folder_parent,
};
use cli_workspaces::folders::{self, TreeRow};
use cli_workspaces::launcher::{self, Launch};
use cli_workspaces::layout::Layout;
use cli_workspaces::paths::{self, Paths};
use cli_workspaces::pty::{Size, SpawnSpec};
use cli_workspaces::state::{self, State as Recent};
use cli_workspaces::tabs::{self, RememberedTab, Returning};
use cli_workspaces::workspaces::{self, SetOptions, WorkspaceOptions};
use cli_workspaces::{color, detect, git, icon};
use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::window::{Color, Effect, EffectsBuilder};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::sessions::Sessions;
use crate::taskbar;

/// Shared state of the desktop app.
pub struct Desktop {
    pub paths: Paths,
    pub sessions: Sessions,
    /// Where new workspaces and sessions start by default.
    pub start_dir: PathBuf,
    pub quitting: std::sync::atomic::AtomicBool,
    /// Documents with edits that aren't saved yet, as the page last said.
    pub unsaved: std::sync::atomic::AtomicUsize,
    /// What is behind the page now, also while the settings dialog only tries it.
    pub look: Mutex<Look>,
    /// For Copy and Paste in Files.
    pub clipboard: Clipboard,
}

/// What the window draws behind the page.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub backdrop: Backdrop,
    /// The page is drawn in its light theme, as it last said.
    pub light: bool,
}

impl Desktop {
    /// Change the look and show it. What `change` leaves alone stays as it is on screen: a new
    /// theme keeps a backdrop that is only being tried.
    fn change_look(
        &self,
        window: &WebviewWindow,
        change: impl FnOnce(&mut Look),
    ) -> tauri::Result<()> {
        let mut look = self.look.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut look);
        look.show(window)
    }
}

pub(crate) type Reply<T> = Result<T, String>;

pub(crate) fn fail(err: impl Into<anyhow::Error>) -> String {
    format!("{:#}", err.into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// Most recently used first.
    workspaces: Vec<WorkspaceView>,
    /// Every folder, parents before their children.
    folders: Vec<FolderView>,
    /// Folders and workspaces in the order the sidebar shows them, all expanded.
    tree: Vec<TreeItem>,
    /// Folders opened without a workspace, most recent first.
    recent_dirs: Vec<RecentDirView>,
    appearance: AppearanceView,
    tools: Vec<ToolView>,
    /// How the notes start that a tool writes by itself: see `Adapter::asides`.
    /// Of all of them, since any can run in a shell.
    asides: Vec<&'static str>,
    profiles: Vec<ProfileView>,
    shell: String,
    start_dir: String,
    icons: Vec<Named>,
    colors: Vec<Named>,
    /// Every layout a workspace can save, in the order to offer them.
    layouts: Vec<LayoutView>,
    config_file: String,
    config_error: Option<String>,
    /// Windows build number, for xterm.js's ConPTY handling. `None` elsewhere.
    windows_build: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceView {
    name: String,
    dir: String,
    /// The folder it's in (`work/clients`), or `None` at the top level.
    folder: Option<String>,
    /// As saved: a built-in name or custom text.
    icon: Option<String>,
    /// What to draw.
    symbol: Option<String>,
    /// As saved: a color name or #RRGGBB.
    color: Option<String>,
    hex: Option<String>,
    /// "now", "5m", "3h", "2d", or "" if never used.
    used: String,
    exists: bool,
    /// The layout id; "single" when none is saved.
    layout: Layout,
    /// What each pane runs, one per pane of `layout`, left to right then top to bottom.
    panes: Vec<Launch>,
    /// Whether the user saved a layout. If not, opening the workspace starts one plain shell.
    has_layout: bool,
    /// The commands saved in it, by name; `value` is the command line.
    commands: Vec<Named>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FolderView {
    /// `work/clients`: what identifies it.
    path: String,
    /// `clients`
    name: String,
    /// `work`, or `None` at the top level.
    parent: Option<String>,
    depth: usize,
    /// Its own color as saved, or `None` (then it takes its parent's or the default).
    color: Option<String>,
    /// The color it's drawn in, own or inherited, as #rrggbb.
    hex: Option<String>,
    /// Workspaces in it, nested ones included.
    count: usize,
}

/// One row of the sidebar tree: `{ "kind": "folder", "path": .. }` or
/// `{ "kind": "workspace", "name": .. }`, with its depth.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum TreeItem {
    Folder { path: String, depth: usize },
    Workspace { name: String, depth: usize },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecentDirView {
    dir: String,
    /// The folder's own name, for menus.
    name: String,
    used: String,
    exists: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppearanceView {
    /// The default folder color as saved, or `None`.
    folder_color: Option<String>,
    folder_hex: Option<String>,
    backdrop: Backdrop,
    /// Background opacity over the backdrop, in percent, as saved (or the default).
    opacity: u8,
    min_opacity: u8,
    default_opacity: u8,
    /// Whether this Windows can show Mica (Windows 11) and Acrylic.
    mica: bool,
    acrylic: bool,
}

#[derive(Serialize)]
struct LayoutView {
    /// "single", "columns", "rows", "main-side", "grid"
    id: &'static str,
    /// "2 side by side"
    name: &'static str,
    panes: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolView {
    id: ToolId,
    name: String,
    installed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileView {
    name: String,
    tool: ToolId,
    installed: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Named {
    name: String,
    value: String,
}

fn pairs(commands: Vec<Named>) -> Vec<(String, String)> {
    let pair = |command: Named| (command.name, command.value);
    commands.into_iter().map(pair).collect()
}

#[derive(Serialize)]
pub struct About {
    /// `0.2.0`: the same for cliws and cliws-app.
    version: &'static str,
    /// Short commit id of the build (`48cf6cb`, `48cf6cb-dirty`), empty outside git.
    commit: &'static str,
}

/// The app's version, for the title bar and the welcome screen.
#[tauri::command]
pub fn about() -> About {
    About {
        version: cli_workspaces::version::VERSION,
        commit: cli_workspaces::version::COMMIT,
    }
}

/// Everything the window shows that comes from config and the system.
#[tauri::command]
pub async fn overview(desk: State<'_, Desktop>) -> Reply<Overview> {
    let paths = &desk.paths;
    let (config, config_error) = match Config::load(&paths.config_file()) {
        Ok(config) => (config, None),
        Err(err) => (Config::default(), Some(fail(err))),
    };
    let recent = Recent::load(&paths.state_file());
    let counts = folders::counts(&config);
    let folder_views = config
        .folder_paths()
        .into_iter()
        .map(|path| FolderView {
            name: folder_name(&path).to_owned(),
            parent: folder_parent(&path).map(str::to_owned),
            depth: path.matches('/').count(),
            color: config.folders.get(&path).and_then(|f| f.color.clone()),
            hex: config.folder_rgb(&path).map(|rgb| rgb.hex()),
            count: counts.get(&path).copied().unwrap_or(0),
            path,
        })
        .collect();
    let tree = folders::tree(&config, &recent, &BTreeSet::new())
        .into_iter()
        .map(|row| match row {
            TreeRow::Folder { path, depth } => TreeItem::Folder { path, depth },
            TreeRow::Workspace { name, depth } => TreeItem::Workspace { name, depth },
        })
        .collect();
    let recent_dirs = recent
        .recent_dirs()
        .into_iter()
        .map(|(dir, at)| RecentDirView {
            dir: dir.to_owned(),
            name: Path::new(dir).file_name().map_or_else(
                || dir.to_owned(),
                |name| name.to_string_lossy().into_owned(),
            ),
            used: state::short_ago(Some(at)),
            exists: Path::new(dir).is_dir(),
        })
        .collect();
    let build = windows_build();
    let appearance = AppearanceView {
        folder_color: config.appearance.folder_color.clone(),
        folder_hex: config.appearance.folder_rgb().map(|rgb| rgb.hex()),
        backdrop: config.appearance.backdrop(),
        opacity: config.appearance.opacity.unwrap_or(DEFAULT_OPACITY),
        min_opacity: MIN_OPACITY,
        default_opacity: DEFAULT_OPACITY,
        mica: build.is_some_and(|build| build >= WINDOWS_11),
        acrylic: build.is_some(),
    };
    let workspaces = recent
        .most_recent_first(config.workspaces.keys().map(String::as_str))
        .into_iter()
        .filter_map(|name| {
            let ws = config.workspaces.get(name)?;
            Some(WorkspaceView {
                name: name.to_owned(),
                dir: ws.dir.display().to_string(),
                folder: ws.folder.clone(),
                icon: ws.icon.clone(),
                symbol: ws.symbol().map(str::to_owned),
                color: ws.color.clone(),
                hex: ws.rgb().map(|rgb| rgb.hex()),
                used: state::short_ago(recent.last_used(name)),
                exists: ws.dir.is_dir(),
                layout: ws.layout(),
                panes: ws.pane_launches(),
                has_layout: ws.has_layout(),
                commands: ws
                    .commands
                    .iter()
                    .map(|(name, line)| Named {
                        name: name.clone(),
                        value: line.clone(),
                    })
                    .collect(),
            })
        })
        .collect();
    let tools: Vec<ToolView> = adapters::all()
        .iter()
        .map(|adapter| ToolView {
            id: adapter.id(),
            name: adapter.display_name().to_owned(),
            installed: detect::find_binary(adapter.binary_name(), paths).is_some(),
        })
        .collect();
    let installed = |tool: ToolId| tools.iter().any(|t| t.id == tool && t.installed);
    let profiles = config
        .profiles
        .iter()
        .map(|(name, profile)| ProfileView {
            name: name.clone(),
            tool: profile.tool,
            installed: installed(profile.tool),
        })
        .collect();
    let shell = workspaces::shell_program(&config, paths)
        .ok()
        .and_then(|path| path.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    Ok(Overview {
        workspaces,
        folders: folder_views,
        tree,
        recent_dirs,
        appearance,
        tools,
        asides: adapters::all()
            .iter()
            .flat_map(|adapter| adapter.asides())
            .copied()
            .collect(),
        profiles,
        shell,
        start_dir: desk.start_dir.display().to_string(),
        icons: icon::BUILT_IN
            .iter()
            .map(|(name, symbol)| Named {
                name: (*name).to_owned(),
                value: (*symbol).to_owned(),
            })
            .collect(),
        colors: color::NAMED
            .iter()
            .map(|(name, rgb)| Named {
                name: (*name).to_owned(),
                value: rgb.hex(),
            })
            .collect(),
        layouts: Layout::ALL
            .into_iter()
            .map(|layout| LayoutView {
                id: layout.id(),
                name: layout.name(),
                panes: layout.pane_count(),
            })
            .collect(),
        config_file: paths.config_file().display().to_string(),
        config_error,
        windows_build: build,
    })
}

/// First Windows 11 build: Mica needs it.
const WINDOWS_11: u32 = 22000;

/// The Windows build number from `ver` ("Microsoft Windows [Version 10.0.26300.10248]").
fn windows_build() -> Option<u32> {
    static BUILD: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *BUILD.get_or_init(|| {
        if !cfg!(windows) {
            return None;
        }
        let shell = std::env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into());
        let mut command = std::process::Command::new(shell);
        command.args(["/d", "/c", "ver"]);
        let text = detect::capture(command, std::time::Duration::from_secs(5))?;
        let version = text.split("Version ").nth(1)?;
        version
            .split('.')
            .nth(2)?
            .trim_end_matches(']')
            .trim()
            .parse()
            .ok()
    })
}

pub(crate) fn optional(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// Create a workspace (`original` is `None`) or edit one, renaming it if
/// `name` differs. Uses the same code as `cliws ws add / set / rename`.
///
/// `layout` is a layout id, or `None` to leave the saved layout as it is (none
/// for a new workspace). `panes` go with `layout` (`None`: all shells) and are
/// ignored without it. "single" with a shell pane removes the layout.
///
/// `commands` are saved commands to add or change, and `remove_commands` names of
/// ones to remove (none for a new workspace). The others stay as they are.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn save_workspace(
    desk: State<'_, Desktop>,
    original: Option<String>,
    name: String,
    dir: String,
    folder: Option<String>,
    icon: Option<String>,
    color: Option<String>,
    layout: Option<String>,
    panes: Option<Vec<Launch>>,
    commands: Vec<Named>,
    remove_commands: Vec<String>,
) -> Reply<()> {
    let paths = &desk.paths;
    let name = name.trim().to_owned();
    let (icon, color) = (optional(icon), optional(color));
    let folder = optional(folder);
    let dir = optional(Some(dir)).map(PathBuf::from);
    let layout = optional(layout)
        .map(|id| id.parse::<Layout>())
        .transpose()
        .map_err(fail)?;
    let panes = layout.and(panes);
    let commands = pairs(commands);
    match optional(original) {
        None => {
            let options = WorkspaceOptions {
                dir,
                folder,
                icon,
                color,
                layout,
                panes: panes.unwrap_or_default(),
                commands,
            };
            workspaces::create(paths, &name, options).map_err(fail)?;
        }
        Some(original) => {
            cli_workspaces::config::validate_workspace_name(&name).map_err(fail)?;
            let options = SetOptions {
                dir,
                clear_folder: folder.is_none(),
                folder,
                clear_icon: icon.is_none(),
                clear_color: color.is_none(),
                icon,
                color,
                layout,
                panes,
                remove_commands,
                commands,
                ..SetOptions::default()
            };
            workspaces::update(paths, &original, options).map_err(fail)?;
            if name != original {
                workspaces::rename_quietly(paths, &original, &name).map_err(fail)?;
            }
        }
    }
    Ok(())
}

/// What is wrong with the commands in the workspace dialog, before it saves them: one answer
/// for each. Never has more than 4 characters of a secret in it.
#[tauri::command]
pub fn check_commands(commands: Vec<Named>) -> Vec<CommandProblems> {
    config::check_commands(&pairs(commands))
}

/// Forget a workspace. The folder itself is never touched.
#[tauri::command]
pub async fn remove_workspace(desk: State<'_, Desktop>, name: String) -> Reply<()> {
    workspaces::forget(&desk.paths, &name).map_err(fail)
}

/// Put a workspace in a folder (`None`: the top level). Dragging in the sidebar.
#[tauri::command]
pub async fn move_workspace(
    desk: State<'_, Desktop>,
    name: String,
    folder: Option<String>,
) -> Reply<()> {
    let folder = optional(folder);
    let options = SetOptions {
        clear_folder: folder.is_none(),
        folder,
        ..SetOptions::default()
    };
    workspaces::update(&desk.paths, &name, options)
        .map(|_| ())
        .map_err(fail)
}

/// Create a folder (`original` is `None`), or rename / move one and set its
/// color. Returns the folder's path as saved. Same code as `cliws folder`.
#[tauri::command]
pub async fn save_folder(
    desk: State<'_, Desktop>,
    original: Option<String>,
    path: String,
    color: Option<String>,
) -> Reply<String> {
    let paths = &desk.paths;
    let color = optional(color);
    match optional(original) {
        None => folders::create(paths, &path, color).map_err(fail),
        Some(original) => {
            let path = folders::rename(paths, &original, &path).map_err(fail)?;
            folders::set_color(paths, &path, color).map_err(fail)?;
            Ok(path)
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedView {
    workspaces: usize,
    folders: usize,
    /// Where they went: the parent folder, or `None` for the top level.
    into: Option<String>,
}

/// Remove a folder. What was inside moves up one level; no workspace is removed.
#[tauri::command]
pub async fn remove_folder(desk: State<'_, Desktop>, path: String) -> Reply<RemovedView> {
    let removed = folders::remove(&desk.paths, &path).map_err(fail)?;
    Ok(RemovedView {
        workspaces: removed.workspaces,
        folders: removed.folders,
        into: removed.into,
    })
}

/// Forget a folder from the recently opened ones. The folder itself is untouched.
#[tauri::command]
pub async fn forget_dir(desk: State<'_, Desktop>, dir: String) -> Reply<()> {
    state::update(&desk.paths.state_file(), |recent| recent.forget_dir(&dir)).map_err(fail)
}

/// The tabs that were open last time, for the window to offer.
#[tauri::command]
pub async fn remembered_tabs(desk: State<'_, Desktop>) -> Reply<Vec<RememberedTab>> {
    Ok(Recent::load(&desk.paths.state_file()).tabs)
}

/// Remember the tabs that are open now, in place of the ones from before.
#[tauri::command]
pub async fn remember_tabs(desk: State<'_, Desktop>, tabs: Vec<RememberedTab>) -> Reply<()> {
    state::update(&desk.paths.state_file(), |state| state.tabs = tabs).map_err(fail)
}

/// What can come back of `tabs` as things are now. Opens and starts nothing.
#[tauri::command]
pub async fn returning_tabs(
    desk: State<'_, Desktop>,
    tabs: Vec<RememberedTab>,
) -> Reply<Returning> {
    let config = Config::load(&desk.paths.config_file()).map_err(fail)?;
    // A directory on a network drive can take a while to answer.
    tauri::async_runtime::spawn_blocking(move || tabs::returning(&config, tabs))
        .await
        .map_err(fail)
}

/// Show `backdrop` behind the window now, without saving it (the settings
/// dialog previews it while open).
#[tauri::command]
pub async fn preview_backdrop(
    desk: State<'_, Desktop>,
    window: WebviewWindow,
    backdrop: Backdrop,
) -> Reply<()> {
    desk.change_look(&window, |look| look.backdrop = backdrop)
        .map_err(fail)
}

/// The page is drawn in its dark or its light theme now: the backdrop follows.
/// Which theme that is, is remembered by the page.
#[tauri::command]
pub async fn window_theme(
    desk: State<'_, Desktop>,
    window: WebviewWindow,
    light: bool,
) -> Reply<()> {
    desk.change_look(&window, |look| look.light = light)
        .map_err(fail)
}

/// Save the appearance settings and show the backdrop. Same code as `cliws folder default-color`.
#[tauri::command]
pub async fn save_appearance(
    desk: State<'_, Desktop>,
    window: WebviewWindow,
    folder_color: Option<String>,
    backdrop: Backdrop,
    opacity: u8,
) -> Reply<()> {
    let appearance = Appearance {
        folder_color: optional(folder_color),
        // Defaults are left out, so the config only holds what the user changed.
        backdrop: (backdrop != Backdrop::None).then_some(backdrop),
        opacity: (opacity != DEFAULT_OPACITY).then_some(opacity),
    };
    folders::save_appearance(&desk.paths, &appearance).map_err(fail)?;
    desk.change_look(&window, |look| look.backdrop = backdrop)
        .map_err(fail)
}

impl Look {
    /// The webview's own background. It must be clear for a backdrop to show through; a solid
    /// window keeps an opaque one, --panel of ui/theme.css, so nothing flashes while the page loads.
    fn background(self) -> Color {
        match self.backdrop {
            Backdrop::None if self.light => Color(0xf3, 0xf3, 0xf6, 255),
            Backdrop::None => Color(0x18, 0x19, 0x1d, 255),
            Backdrop::Mica | Backdrop::Acrylic => Color(0, 0, 0, 0),
        }
    }

    /// Turn the window's backdrop effect on or off. The page draws its background over it with
    /// the chosen opacity.
    pub fn show(self, window: &WebviewWindow) -> tauri::Result<()> {
        window.set_background_color(Some(self.background()))?;
        let effect = EffectsBuilder::new();
        match (self.backdrop, self.light) {
            (Backdrop::None, _) => window.set_effects(None),
            (Backdrop::Mica, true) => window.set_effects(effect.effect(Effect::MicaLight).build()),
            (Backdrop::Mica, false) => window.set_effects(effect.effect(Effect::MicaDark).build()),
            (Backdrop::Acrylic, light) => window.set_effects(
                effect
                    .effect(Effect::Acrylic)
                    .color(if light {
                        Color(243, 243, 246, 96)
                    } else {
                        Color(16, 18, 22, 96)
                    })
                    .build(),
            ),
        }
    }
}

/// The backdrop saved in the config, for the window's start.
pub fn saved_backdrop(paths: &Paths) -> Backdrop {
    Config::load(&paths.config_file())
        .map(|config| config.appearance.backdrop())
        .unwrap_or_default()
}

/// Tell the taskbar how many tabs are waiting, and flash the window's button there if asked.
/// A number and a yes or no: nothing a session says leaves the window.
#[tauri::command]
pub fn show_waiting(window: WebviewWindow, tabs: u32, flash: bool) -> Reply<()> {
    if flash {
        taskbar::flash(&window).map_err(fail)?;
    }
    taskbar::show_waiting(&window, tabs).map_err(fail)
}

/// Native folder picker. `None` if the user cancelled.
#[tauri::command]
pub async fn pick_folder(app: AppHandle, start: Option<String>) -> Reply<Option<String>> {
    let mut dialog = app.dialog().file().set_title("Choose a folder");
    if let Some(start) = optional(start).filter(|s| Path::new(s).is_dir()) {
        dialog = dialog.set_directory(start);
    }
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_folder())
        .await
        .map_err(fail)?;
    Ok(picked
        .and_then(|path| path.into_path().ok())
        .map(|path| paths::strip_verbatim(path).display().to_string()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitView {
    /// `host/owner/repo` (or the folder name), plus ` (subdir)` when the folder is inside the repo.
    repo: String,
    /// The branch, or `None` when HEAD is detached (then `commit` says where).
    branch: Option<String>,
    /// Short commit id; `None` before the first commit.
    commit: Option<String>,
    has_upstream: bool,
    ahead: u32,
    behind: u32,
    staged: u32,
    modified: u32,
    untracked: u32,
    conflicted: u32,
    /// The whole status in one line, as `cliws ws list` shows it: `main ^1 ~2 ?1`.
    status: String,
    tone: git::Tone,
}

/// Repository and status of `dir`, or `None` outside a repository.
#[tauri::command]
pub async fn git_status(desk: State<'_, Desktop>, dir: String) -> Reply<Option<GitView>> {
    let Some(git_bin) = detect::find_binary("git", &desk.paths) else {
        return Ok(None);
    };
    let dir = PathBuf::from(dir);
    tauri::async_runtime::spawn_blocking(move || {
        let repo = git::repo_info(&git_bin, &dir)?;
        let status = git::status(&git_bin, &dir)?;
        Some(GitView {
            repo: repo.label(),
            status: status.to_string(),
            tone: status.tone(),
            has_upstream: status.has_upstream,
            ahead: status.ahead,
            behind: status.behind,
            staged: status.staged,
            modified: status.modified,
            untracked: status.untracked,
            conflicted: status.conflicted,
            branch: status.branch,
            commit: status.commit,
        })
    })
    .await
    .map_err(fail)
}

/// Start a shell, a CLI or a saved command in `dir` and stream its output to `output`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn open_session(
    desk: State<'_, Desktop>,
    dir: String,
    workspace: Option<String>,
    launch: Launch,
    rows: u16,
    cols: u16,
    output: Channel<InvokeResponseBody>,
) -> Reply<u64> {
    let paths = &desk.paths;
    let config = Config::load(&paths.config_file()).map_err(fail)?;
    let workspace = optional(workspace);
    let spec = launcher::session_spec(
        paths,
        &config,
        Path::new(&dir),
        workspace.as_deref(),
        &launch,
    )
    .map_err(fail)?;
    start_session(
        &desk,
        &spec,
        workspace.as_deref(),
        &launch.label(),
        Size::new(rows, cols),
        output,
    )
}

/// Start what `spec` says and remember where: the workspace as used, else the
/// folder as opened. `what` is for the log.
pub(crate) fn start_session(
    desk: &Desktop,
    spec: &SpawnSpec,
    workspace: Option<&str>,
    what: &str,
    size: Size,
    output: Channel<InvokeResponseBody>,
) -> Reply<u64> {
    let paths = &desk.paths;
    let node = detect::find_binary("node", paths);
    let id = desk
        .sessions
        .open(spec, size, node.as_deref(), output)
        .map_err(fail)?;
    let dir = spec.cwd.display().to_string();
    match workspace {
        Some(name) => workspaces::mark_used(paths, name),
        None => remember_dir(paths, &dir),
    }
    tracing::info!(id, what, dir, "desktop session opened");
    Ok(id)
}

/// Record a folder opened without a workspace, for "recent folders". A
/// convenience: failures are only logged.
fn remember_dir(paths: &Paths, dir: &str) {
    let opened = |recent: &mut Recent| recent.touch_dir(dir, state::now());
    if let Err(err) = state::update(&paths.state_file(), opened) {
        tracing::warn!(%err, "couldn't save recent folders");
    }
}

/// Keys the user typed (as xterm.js encoded them).
#[tauri::command]
pub fn write_session(desk: State<'_, Desktop>, id: u64, data: String) {
    desk.sessions.write(id, data.into_bytes());
}

/// Raw bytes from xterm.js (some mouse reports).
#[tauri::command]
pub fn write_session_bytes(desk: State<'_, Desktop>, id: u64, data: Vec<u8>) {
    desk.sessions.write(id, data);
}

#[tauri::command]
pub fn resize_session(desk: State<'_, Desktop>, id: u64, rows: u16, cols: u16) {
    desk.sessions.resize(id, Size::new(rows, cols));
}

#[tauri::command]
pub fn close_session(desk: State<'_, Desktop>, id: u64) {
    desk.sessions.close(id);
}

/// After the page (re)loads, sessions from before can't be reached anymore: end them.
#[tauri::command]
pub fn reset_sessions(desk: State<'_, Desktop>) {
    desk.sessions.close_all();
}

/// End every session and close the app. The window asks first.
#[tauri::command]
pub fn quit(app: AppHandle) {
    let desk = app.state::<Desktop>();
    desk.quitting
        .store(true, std::sync::atomic::Ordering::SeqCst);
    desk.sessions.close_all();
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frame's color in one theme of the page's style sheet.
    fn panel(theme: &str) -> Color {
        let css = include_str!("../ui/theme.css");
        let (_, block) = css
            .split_once(&format!(":root[data-theme=\"{theme}\"]"))
            .expect("the theme");
        let (_, value) = block.split_once("--panel: rgb(").expect("its --panel");
        let mut parts = value.split([' ', '/']).map(|part| part.parse().unwrap());
        let mut next = || parts.next().expect("three numbers");
        Color(next(), next(), next(), 255)
    }

    #[test]
    fn a_solid_window_starts_in_the_color_of_its_page() {
        let look = |light| Look {
            backdrop: Backdrop::None,
            light,
        };
        assert_eq!(look(false).background(), panel("dark"));
        assert_eq!(look(true).background(), panel("light"));
    }

    #[test]
    fn a_backdrop_shows_through_in_both_themes() {
        for backdrop in [Backdrop::Mica, Backdrop::Acrylic] {
            for light in [false, true] {
                assert_eq!(Look { backdrop, light }.background(), Color(0, 0, 0, 0));
            }
        }
    }
}
