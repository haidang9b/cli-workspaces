//! Commands the window can call. Everything goes through the same library
//! code as the `termdock` CLI, so the window and the CLI always agree.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use termdock::adapters::{self, ToolId};
use termdock::config::Config;
use termdock::launcher::{self, Launch};
use termdock::paths::{self, Paths};
use termdock::pty::Size;
use termdock::state::{self, State as Recent};
use termdock::workspaces::{self, SetOptions, WorkspaceOptions};
use termdock::{color, detect, git, icon};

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
/// `name` differs. Uses the same code as `termdock ws add / set / rename`.
#[tauri::command]
pub async fn save_workspace(
    desk: State<'_, Desktop>,
    original: Option<String>,
    name: String,
    dir: String,
    icon: Option<String>,
    color: Option<String>,
) -> Reply<()> {
    let paths = &desk.paths;
    let name = name.trim().to_owned();
    let (icon, color) = (optional(icon), optional(color));
    let dir = optional(Some(dir)).map(PathBuf::from);
    match optional(original) {
        None => {
            workspaces::create(paths, &name, WorkspaceOptions { dir, icon, color })
                .map_err(fail)?;
        }
        Some(original) => {
            termdock::config::validate_workspace_name(&name).map_err(fail)?;
            let options = SetOptions {
                dir,
                clear_icon: icon.is_none(),
                clear_color: color.is_none(),
                icon,
                color,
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
    repo: String,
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
