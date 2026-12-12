//! Commands the window can call. Everything goes through the same library
//! code as the `cliws` CLI, so the window and the CLI always agree.

use std::path::{Path, PathBuf};

use cli_workspaces::adapters::{self, ToolId};
use cli_workspaces::config::Config;
use cli_workspaces::launcher::{self, Launch};
use cli_workspaces::layout::Layout;
use cli_workspaces::paths::{self, Paths};
use cli_workspaces::pty::Size;
use cli_workspaces::state::{self, State as Recent};
use cli_workspaces::workspaces::{self, SetOptions, WorkspaceOptions};
use cli_workspaces::{color, detect, git, icon};
use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::sessions::Sessions;

/// Shared state of the desktop app.
pub struct Desktop {
    pub paths: Paths,
    pub sessions: Sessions,
    /// Where new workspaces and sessions start by default.
    pub start_dir: PathBuf,
    pub quitting: std::sync::atomic::AtomicBool,
}

type Reply<T> = Result<T, String>;

fn fail(err: impl Into<anyhow::Error>) -> String {
    format!("{:#}", err.into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    workspaces: Vec<WorkspaceView>,
    tools: Vec<ToolView>,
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

#[derive(Serialize)]
struct Named {
    name: String,
    value: String,
}

fn short_ago(then: Option<u64>) -> String {
    match state::ago(then, state::now()).as_str() {
        "never" => String::new(),
        "just now" => "now".to_owned(),
        other => other.trim_end_matches(" ago").to_owned(),
    }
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
    let workspaces = recent
        .most_recent_first(config.workspaces.keys().map(String::as_str))
        .into_iter()
        .filter_map(|name| {
            let ws = config.workspaces.get(name)?;
            Some(WorkspaceView {
                name: name.to_owned(),
                dir: ws.dir.display().to_string(),
                icon: ws.icon.clone(),
                symbol: ws.symbol().map(str::to_owned),
                color: ws.color.clone(),
                hex: ws.rgb().map(|rgb| rgb.hex()),
                used: short_ago(recent.last_used(name)),
                exists: ws.dir.is_dir(),
                layout: ws.layout(),
                panes: ws.pane_launches(),
                has_layout: ws.has_layout(),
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
        tools,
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
        windows_build: windows_build(),
    })
}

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

fn optional(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// Create a workspace (`original` is `None`) or edit one, renaming it if
/// `name` differs. Uses the same code as `cliws ws add / set / rename`.
///
/// `layout` is a layout id, or `None` to leave the saved layout as it is (none
/// for a new workspace). `panes` go with `layout` (`None`: all shells) and are
/// ignored without it. "single" with a shell pane removes the layout.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn save_workspace(
    desk: State<'_, Desktop>,
    original: Option<String>,
    name: String,
    dir: String,
    icon: Option<String>,
    color: Option<String>,
    layout: Option<String>,
    panes: Option<Vec<Launch>>,
) -> Reply<()> {
    let paths = &desk.paths;
    let name = name.trim().to_owned();
    let (icon, color) = (optional(icon), optional(color));
    let dir = optional(Some(dir)).map(PathBuf::from);
    let layout = optional(layout)
        .map(|id| id.parse::<Layout>())
        .transpose()
        .map_err(fail)?;
    let panes = layout.and(panes);
    match optional(original) {
        None => {
            let options = WorkspaceOptions {
                dir,
                icon,
                color,
                layout,
                panes: panes.unwrap_or_default(),
            };
            workspaces::create(paths, &name, options).map_err(fail)?;
        }
        Some(original) => {
            cli_workspaces::config::validate_workspace_name(&name).map_err(fail)?;
            let options = SetOptions {
                dir,
                clear_icon: icon.is_none(),
                clear_color: color.is_none(),
                icon,
                color,
                layout,
                panes,
                clear_layout: false,
            };
            workspaces::update(paths, &original, options).map_err(fail)?;
            if name != original {
                workspaces::rename_quietly(paths, &original, &name).map_err(fail)?;
            }
        }
    }
    Ok(())
}

/// Forget a workspace. The folder itself is never touched.
#[tauri::command]
pub async fn remove_workspace(desk: State<'_, Desktop>, name: String) -> Reply<()> {
    workspaces::forget(&desk.paths, &name).map_err(fail)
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
    /// "good" (clean, in sync), "warn" (changes or ahead/behind), "bad" (conflicts).
    tone: &'static str,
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
        let tone = if status.conflicted > 0 {
            "bad"
        } else if status.is_clean() && status.ahead == 0 && status.behind == 0 {
            "good"
        } else {
            "warn"
        };
        Some(GitView {
            repo: match repo.subdir {
                Some(subdir) => format!("{} ({subdir})", repo.name),
                None => repo.name,
            },
            status: status.to_string(),
            tone,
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

/// Start a shell or a CLI in `dir` and stream its output to `output`.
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
    let node = detect::find_binary("node", paths);
    let id = desk
        .sessions
        .open(&spec, Size::new(rows, cols), node.as_deref(), output)
        .map_err(fail)?;
    if let Some(name) = &workspace {
        workspaces::mark_used(paths, name);
    }
    tracing::info!(id, what = %launch.label(), dir, "desktop session opened");
    Ok(id)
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
