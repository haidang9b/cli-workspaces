//! `cliws ws ...`: saved folders with a name, icon and color, optionally
//! grouped in folders (see `folders.rs`).
//!
//! A workspace remembers a folder. Opening one starts a plain shell there.
//! The user can also save a layout by hand: then the desktop window opens the
//! workspace as one tab split into panes, each starting the program saved for
//! it (a shell, a CLI, or a command saved in the workspace). A command starts only
//! when the user picks it or opens such a layout. Removing a workspace never touches
//! the folder.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use anyhow::{Context, Result, ensure};
use unicode_width::UnicodeWidthStr;

use crate::color;
use crate::config::{
    Config, ConfigFile, Workspace, folder_contains, folder_name, normalize_folder_path,
    pane_count_mismatch, validate_workspace_name,
};
use crate::detect;
use crate::folders::{self, TreeRow};
use crate::git;
use crate::icon;
use crate::launcher::{self, Launch};
use crate::layout::Layout;
use crate::paths::{self, Paths};
use crate::state::{self, State};
use crate::term::{self, pad};

/// `ws list [FOLDER]`: the workspace tree (or one folder of it), with each
/// workspace's repository and git status.
pub fn list(paths: &Paths, only: Option<&str>) -> Result<()> {
    let config = Config::load(&paths.config_file())?;
    let only = only.map(normalize_folder_path).transpose()?;
    if let Some(folder) = &only {
        ensure!(
            config.has_folder(folder),
            "no folder named {folder:?}; see `cliws folder list`"
        );
    }
    if config.workspaces.is_empty() && config.folders.is_empty() {
        println!("No workspaces yet. Save the current folder with `cliws ws add <name>`.");
        return Ok(());
    }
    let git = detect::find_binary("git", paths);
    let state = State::load(&paths.state_file());
    let now = state::now();
    let inside = |folder: Option<&str>| match (&only, folder) {
        (None, _) => true,
        (Some(only), Some(folder)) => folder_contains(only, folder),
        (Some(_), None) => false,
    };
    // With a folder given, it's the top of what's shown.
    let skip = only
        .as_deref()
        .map_or(0, |folder| folder.matches('/').count());
    let tree: Vec<TreeRow> = folders::tree(&config, &state, &BTreeSet::new())
        .into_iter()
        .filter(|row| match row {
            TreeRow::Folder { path, .. } => inside(Some(path)),
            TreeRow::Workspace { name, .. } => inside(config.workspaces[name].folder.as_deref()),
        })
        .collect();
    let rows: Vec<Row> = thread::scope(|scope| {
        let handles: Vec<_> = tree
            .iter()
            .map(|row| {
                let git = git.as_deref();
                let depth = row.depth() - skip;
                let (name, ws) = match row {
                    TreeRow::Folder { path, .. } => (path.as_str(), None),
                    TreeRow::Workspace { name, .. } => (
                        name.as_str(),
                        config.workspaces.get_key_value(name).map(|(_, ws)| ws),
                    ),
                };
                let used = ws
                    .map(|_| state::ago(state.last_used(name), now))
                    .unwrap_or_default();
                scope.spawn(move || Row {
                    name,
                    ws,
                    depth,
                    used,
                    git: ws.map(|ws| GitColumns::read(git, &ws.dir)),
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .collect()
    });

    let on = term::color_enabled();
    // Pad by screen cells, not chars: an emoji icon takes two cells.
    let width = |text: &dyn Fn(&Row) -> String| {
        rows.iter()
            .filter(|row| row.ws.is_some())
            .map(|row| text(row).width())
            .max()
            .unwrap_or(0)
    };
    let label_w = width(&|row| row.label());
    let used_w = width(&|row| row.used.clone());
    let repo_w = width(&|row| row.git.as_ref().map(|g| g.repo.clone()).unwrap_or_default());
    let status_w = width(&|row| {
        row.git
            .as_ref()
            .map(|g| g.status.clone())
            .unwrap_or_default()
    });
    for row in &rows {
        let indent = "  ".repeat(row.depth);
        let (Some(ws), Some(git)) = (row.ws, &row.git) else {
            let folder = folders::painted(folder_name(row.name), config.folder_rgb(row.name), on);
            println!("{indent}{folder}");
            continue;
        };
        let label = row.label();
        println!(
            "{}  {}  {}  {}  {}",
            pad(
                &format!("{indent}{}", painted_label(row.name, ws, on)),
                label.width(),
                label_w
            ),
            pad(&row.used, row.used.width(), used_w),
            pad(&git.repo, git.repo.width(), repo_w),
            pad(&git.status, git.status.width(), status_w),
            ws.dir.display()
        );
    }
    Ok(())
}

/// Everything about one workspace, as `ws show` prints it.
pub fn show(paths: &Paths, name: &str) -> Result<()> {
    let config = Config::load(&paths.config_file())?;
    let ws = config.workspace(name)?;
    let state = State::load(&paths.state_file());
    let on = term::color_enabled();
    let git = detect::find_binary("git", paths);

    println!("{}", painted_label(name, ws, on));
    println!("  dir        {}", ws.dir.display());
    if let Some(folder) = &ws.folder {
        println!(
            "  in folder  {}",
            folders::painted(folder, config.folder_rgb(folder), on)
        );
    }
    if let (Some(icon), Some(symbol)) = (&ws.icon, ws.symbol()) {
        let painted = term::paint(symbol, ws.rgb(), on);
        if icon == symbol {
            println!("  icon       {painted}");
        } else {
            println!("  icon       {painted} ({icon})");
        }
    }
    if let Some(color) = &ws.color {
        match ws.rgb().filter(|_| on) {
            Some(rgb) => println!("  color      {} {color}", term::swatch(rgb, on)),
            None => println!("  color      {color}"),
        }
    }
    if ws.has_layout() {
        let layout = ws.layout();
        println!("  layout     {layout} ({})", layout.name());
        println!("  panes      {}", pane_labels(ws));
    }
    let name_w = ws.commands.keys().map(String::len).max().unwrap_or(0);
    for (i, (command, line)) in ws.commands.iter().enumerate() {
        let heading = if i == 0 { "commands" } else { "" };
        println!("  {heading:<9}  {command:<name_w$}  {line}");
    }
    println!(
        "  last used  {}",
        state::ago(state.last_used(name), state::now())
    );
    if !ws.dir.is_dir() {
        println!("  (the folder doesn't exist anymore)");
        return Ok(());
    }
    let repo = git.as_deref().and_then(|git| git::repo_info(git, &ws.dir));
    match repo {
        Some(repo) => {
            println!("  repository {}", repo.name);
            println!("  repo root  {}", repo.root.display());
            if let Some(subdir) = &repo.subdir {
                println!("  inside     {subdir}");
            }
            if let Some(status) = git.as_deref().and_then(|git| git::status(git, &ws.dir)) {
                println!("  branch     {status}");
            }
        }
        None => println!("  repository (not a git repository)"),
    }
    Ok(())
}

/// Preview the built-in icons, each drawn in a palette color.
pub fn icons() {
    let on = term::color_enabled();
    let palette: Vec<_> = color::NAMED.iter().map(|(_, rgb)| *rgb).collect();
    for (i, (name, symbol)) in icon::BUILT_IN.iter().enumerate() {
        let rgb = palette[i % palette.len()];
        println!("  {:3}  {name}", term::paint(symbol, Some(rgb), on));
    }
    println!(
        "\nOr use your own: 1-{} characters, e.g. --icon AP or an emoji.\n\
         Built-in icons and letters are drawn in the workspace's color; emoji keep their own.",
        crate::config::MAX_ICON_CHARS
    );
}

/// List the layouts a workspace can save.
pub fn layouts() {
    for layout in Layout::ALL {
        println!("  {:<9}  {}", layout.id(), layout.name());
    }
    println!(
        "\nSave one with `cliws ws set <name> --layout <id> --pane <program> ...`: one --pane\n\
         per pane, left to right then top to bottom, or none for all shells. A program is\n\
         shell, a CLI such as claude, <cli>:<profile> such as claude:work, or run:<command>\n\
         such as run:dev for a command saved in the workspace.\n\
         The desktop window opens such a workspace as one tab split into those panes."
    );
}

/// "claude:work, shell, gemini, shell"
fn pane_labels(ws: &Workspace) -> String {
    ws.pane_launches()
        .iter()
        .map(Launch::label)
        .collect::<Vec<_>>()
        .join(", ")
}

/// A line about the saved layout for `ws add` / `ws set`, if there is one.
fn print_layout(ws: &Workspace) {
    if ws.has_layout() {
        let layout = ws.layout();
        println!(
            "Layout {layout} ({}): {} (used by the desktop window).",
            layout.name(),
            pane_labels(ws)
        );
    }
}

/// Preview the named colors.
pub fn colors() {
    let on = term::color_enabled();
    for (name, rgb) in color::NAMED {
        if on {
            println!("  {}  {name:8} {}", term::swatch(*rgb, on), rgb.hex());
        } else {
            println!("  {name:8} {}", rgb.hex());
        }
    }
    println!("\nOr any #RRGGBB, e.g. --color \"#1E90FF\".");
}

/// Icon and name in the workspace's color.
fn painted_label(name: &str, ws: &Workspace, on: bool) -> String {
    term::paint(&ws.label(name), ws.rgb(), on)
}

/// A row of `ws list`: a workspace, or a folder (`ws` and `git` are `None`,
/// `name` is the folder's path).
struct Row<'a> {
    name: &'a str,
    ws: Option<&'a Workspace>,
    depth: usize,
    used: String,
    git: Option<GitColumns>,
}

impl Row<'_> {
    /// The icon and name, indented like the tree, as it takes up screen cells.
    fn label(&self) -> String {
        let label = self.ws.map_or_else(String::new, |ws| ws.label(self.name));
        format!("{}{label}", "  ".repeat(self.depth))
    }
}

/// The repository and branch columns of `ws list`.
struct GitColumns {
    repo: String,
    status: String,
}

impl GitColumns {
    fn read(git: Option<&Path>, dir: &Path) -> Self {
        if !dir.is_dir() {
            return Self {
                repo: "(folder missing)".to_owned(),
                status: String::new(),
            };
        }
        let Some(git) = git else {
            return Self {
                repo: "-".to_owned(),
                status: "(git not found)".to_owned(),
            };
        };
        match git::repo_info(git, dir) {
            Some(repo) => Self {
                repo: match &repo.subdir {
                    Some(subdir) => format!("{} ({subdir})", repo.name),
                    None => repo.name,
                },
                status: git::status(git, dir).map_or_else(|| "?".to_owned(), |s| s.to_string()),
            },
            None => Self {
                repo: "-".to_owned(),
                status: "(no repo)".to_owned(),
            },
        }
    }
}

#[derive(Debug, Default)]
pub struct WorkspaceOptions {
    pub dir: Option<PathBuf>,
    /// The folder to put it in, such as `work/clients`, as typed. `None`: the top level.
    pub folder: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    /// `None`: no layout, so opening the workspace starts one plain shell.
    pub layout: Option<Layout>,
    /// What each pane of the layout runs, in pane order. Empty: all shells.
    pub panes: Vec<Launch>,
    /// Commands to save in it, as (name, command line). A pane can run one of them.
    pub commands: Vec<(String, String)>,
}

/// Save a folder (default: the current one) as a workspace.
pub fn add(paths: &Paths, name: &str, options: WorkspaceOptions) -> Result<()> {
    let created = create(paths, name, options)?;
    println!(
        "Saved workspace {} -> {}",
        created.workspace.label(name),
        created.workspace.dir.display()
    );
    if !created.same_folder_as.is_empty() {
        println!("Same folder as: {}", created.same_folder_as.join(", "));
    }
    print_layout(&created.workspace);
    Ok(())
}

/// A workspace that was just saved.
pub struct Created {
    pub workspace: Workspace,
    /// Other workspaces pointing at the same folder.
    pub same_folder_as: Vec<String>,
}

/// Save a new workspace without printing anything. Shared by `ws add` and the TUI.
pub fn create(paths: &Paths, name: &str, options: WorkspaceOptions) -> Result<Created> {
    validate_workspace_name(name)?;
    let config = Config::load(&paths.config_file())?;
    ensure!(
        !config.workspaces.contains_key(name),
        "workspace {name:?} already exists; change it with `cliws ws set {name} ...` \
         or pick another name"
    );
    let dir = existing_dir(&paths.cwd, options.dir.as_deref().unwrap_or(Path::new(".")))?;
    let mut workspace = Workspace::new(dir);
    workspace.folder = options
        .folder
        .as_deref()
        .map(normalize_folder_path)
        .transpose()?;
    workspace.icon = options.icon;
    workspace.color = options.color;
    save_commands(&mut workspace, &options.commands);
    set_layout(
        &config,
        name,
        &mut workspace,
        options.layout.unwrap_or_default(),
        options.panes,
    )?;

    let mut file = ConfigFile::open(&paths.config_file())?;
    if let Some(folder) = &workspace.folder {
        file.ensure_folder(folder)?;
    }
    file.set_workspace(name, &workspace)?;
    file.save()?;
    mark_used(paths, name);
    let same_folder_as = config
        .workspaces
        .iter()
        .filter(|(_, other)| other.dir == workspace.dir)
        .map(|(other, _)| other.clone())
        .collect();
    Ok(Created {
        workspace,
        same_folder_as,
    })
}

#[derive(Debug, Default)]
pub struct SetOptions {
    pub dir: Option<PathBuf>,
    /// Move it to this folder (as typed). Applied after `clear_folder`.
    pub folder: Option<String>,
    /// Move it to the top level, out of any folder.
    pub clear_folder: bool,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub clear_icon: bool,
    pub clear_color: bool,
    /// A new layout. Without `panes`, every pane becomes a shell.
    pub layout: Option<Layout>,
    /// New programs for the panes, in pane order. Without `layout`, the
    /// current layout stays and the count must match it.
    pub panes: Option<Vec<Launch>>,
    /// Go back to no layout: one plain shell. Applied before `layout` / `panes`.
    pub clear_layout: bool,
    /// Names of saved commands to remove. Applied before `commands`, and both before
    /// the layout. Refused while a pane of the layout runs it.
    pub remove_commands: Vec<String>,
    /// Commands to save, as (name, command line). A name in use gets the new line.
    pub commands: Vec<(String, String)>,
}

/// Split `dev=npm run dev`, as `ws set --command` takes it.
pub fn split_command(text: &str) -> Result<(String, String)> {
    let (name, line) = text
        .split_once('=')
        .context("a saved command needs a name: --command dev=\"npm run dev\"")?;
    Ok((name.to_owned(), line.to_owned()))
}

/// Change a workspace's folder, icon, color, layout, commands or folder.
pub fn set(paths: &Paths, name: &str, options: SetOptions) -> Result<()> {
    let workspace = update(paths, name, options)?;
    println!("Updated workspace {}.", workspace.label(name));
    print_layout(&workspace);
    Ok(())
}

/// Change a workspace's folder, icon, color, layout or commands without printing.
/// Shared with the desktop app.
pub fn update(paths: &Paths, name: &str, options: SetOptions) -> Result<Workspace> {
    let config = Config::load(&paths.config_file())?;
    let mut workspace = config.workspace(name)?.clone();
    if let Some(dir) = &options.dir {
        workspace.dir = existing_dir(&paths.cwd, dir)?;
    }
    if options.clear_folder {
        workspace.folder = None;
    }
    if let Some(folder) = &options.folder {
        workspace.folder = Some(normalize_folder_path(folder)?);
    }
    if options.clear_icon {
        workspace.icon = None;
    }
    if options.icon.is_some() {
        workspace.icon = options.icon;
    }
    if options.clear_color {
        workspace.color = None;
    }
    if options.color.is_some() {
        workspace.color = options.color;
    }
    // Before the layout, whose panes may run a command saved in the same call.
    for command in &options.remove_commands {
        config.command(name, command)?;
        workspace.commands.remove(command);
    }
    save_commands(&mut workspace, &options.commands);
    if options.clear_layout {
        workspace.layout = None;
        workspace.panes.clear();
    }
    if options.layout.is_some() || options.panes.is_some() {
        let layout = options.layout.unwrap_or_else(|| workspace.layout());
        let panes = options.panes.unwrap_or_default();
        set_layout(&config, name, &mut workspace, layout, panes)?;
    }
    for command in &options.remove_commands {
        let panes = workspace.panes_running(command);
        ensure!(
            panes.is_empty() || workspace.commands.contains_key(command),
            "workspace {name:?}: command {command:?} can't be removed, because {}; \
             change the layout first, with --pane or --no-layout",
            match panes.as_slice() {
                [pane] => format!("pane {pane} of its layout runs it"),
                panes => {
                    let numbers: Vec<_> = panes.iter().map(usize::to_string).collect();
                    format!("panes {} of its layout run it", numbers.join(" and "))
                }
            }
        );
    }
    let mut file = ConfigFile::open(&paths.config_file())?;
    if let Some(folder) = &workspace.folder {
        file.ensure_folder(folder)?;
    }
    file.set_workspace(name, &workspace)?;
    file.save()?;
    Ok(workspace)
}

/// Add `commands` to `workspace`. A name in use gets the new line.
fn save_commands(workspace: &mut Workspace, commands: &[(String, String)]) {
    for (command, line) in commands {
        let (command, line) = (command.trim().to_owned(), line.trim().to_owned());
        workspace.commands.insert(command, line);
    }
}

/// Give `workspace` the layout `layout` with `panes` (empty: all shells),
/// storing as little as possible: one plain shell is the same as no layout,
/// and panes that are all shells are left out. A profile named in a new or
/// changed pane must exist and be for that pane's CLI, and a command must be
/// one of the workspace's. An unchanged pane isn't checked again, so a profile
/// removed since doesn't block other edits.
fn set_layout(
    config: &Config,
    name: &str,
    workspace: &mut Workspace,
    layout: Layout,
    panes: Vec<Launch>,
) -> Result<()> {
    ensure!(
        panes.is_empty() || panes.len() == layout.pane_count(),
        "workspace {name:?}: {}",
        pane_count_mismatch(layout, panes.len())
    );
    let before = workspace.pane_launches();
    for (i, pane) in panes.iter().enumerate() {
        if let Launch::Tool {
            tool,
            profile: Some(profile),
        } = pane
            && before.get(i) != Some(pane)
        {
            let saved = config
                .profile(profile)
                .with_context(|| format!("workspace {name:?}, pane {}", i + 1))?;
            ensure!(
                saved.tool == *tool,
                "workspace {name:?}, pane {}: profile {profile:?} is for {}, not {tool}",
                i + 1,
                saved.tool
            );
        }
        if let Launch::Command { name: command } = pane
            && before.get(i) != Some(pane)
        {
            ensure!(
                workspace.commands.contains_key(command),
                "workspace {name:?}, pane {}: no command named {command:?}; save one with \
                 `cliws ws set {name} --command {command}=\"...\"`",
                i + 1
            );
        }
    }
    if panes.iter().all(|pane| *pane == Launch::Shell) {
        workspace.layout = (layout != Layout::Single).then_some(layout);
        workspace.panes = Vec::new();
    } else {
        workspace.layout = Some(layout);
        workspace.panes = panes;
    }
    Ok(())
}

pub fn rename(paths: &Paths, old: &str, new: &str) -> Result<()> {
    rename_quietly(paths, old, new)?;
    println!("Renamed workspace {old:?} to {new:?}.");
    Ok(())
}

/// Rename without printing; keeps the recent-list entry. Shared with the desktop app.
pub fn rename_quietly(paths: &Paths, old: &str, new: &str) -> Result<()> {
    let mut file = ConfigFile::open(&paths.config_file())?;
    file.rename_workspace(old, new)?;
    file.save()?;
    update_state(paths, |state| state.rename_workspace(old, new));
    Ok(())
}

pub fn remove(paths: &Paths, name: &str) -> Result<()> {
    forget(paths, name)?;
    println!("Forgot workspace {name:?}. The folder itself was not touched.");
    Ok(())
}

/// Remove a workspace from the config without printing. The folder is never touched.
pub fn forget(paths: &Paths, name: &str) -> Result<()> {
    let mut file = ConfigFile::open(&paths.config_file())?;
    ensure!(file.remove_workspace(name), "no workspace named {name:?}");
    file.save()?;
    update_state(paths, |state| state.forget_workspace(name));
    Ok(())
}

/// Print the folder, for scripts: `for /f "delims=" %d in ('cliws ws path api') do cd /d %d`
pub fn path(paths: &Paths, name: &str) -> Result<()> {
    let config = Config::load(&paths.config_file())?;
    println!("{}", config.workspace(name)?.dir.display());
    Ok(())
}

/// Open a plain shell in the workspace folder. Inside Windows Terminal this is
/// a new tab with the workspace's icon in the title and its color on the tab;
/// otherwise (or with `here`) the shell runs in this console.
pub fn open(paths: &Paths, name: &str, here: bool) -> Result<i32> {
    let config = Config::load(&paths.config_file())?;
    let workspace = config.workspace(name)?;
    ensure!(
        workspace.dir.is_dir(),
        "folder {} doesn't exist anymore; point the workspace somewhere else with \
         `cliws ws set {name} --dir <DIR>`",
        workspace.dir.display()
    );

    mark_used(paths, name);
    let in_windows_terminal = std::env::var_os("WT_SESSION").is_some();
    if !here
        && in_windows_terminal
        && let Some(wt) = detect::find_binary("wt", paths)
    {
        let status = Command::new(&wt)
            .args(wt_new_tab_args(name, workspace))
            .status()
            .with_context(|| format!("starting {}", wt.display()))?;
        return Ok(status.code().unwrap_or(1));
    }

    let mut shell = Command::new(shell_program(&config, paths)?);
    shell
        .current_dir(&workspace.dir)
        .env("CLIWS_WORKSPACE", name);
    println!(
        "Opening a shell in {} ({}). Type `exit` to come back.",
        workspace.dir.display(),
        workspace.label(name)
    );
    launcher::wait_for(shell, &format!("shell for workspace {name}"))
}

/// Record that a workspace was just used, for the recent list.
pub fn mark_used(paths: &Paths, name: &str) {
    update_state(paths, |state| state.touch_workspace(name, state::now()));
}

/// Load, change and save `state.json`. The recent list is a convenience, so
/// a failure is logged rather than failing the command.
fn update_state(paths: &Paths, change: impl FnOnce(&mut State)) {
    if let Err(err) = state::update(&paths.state_file(), change) {
        tracing::warn!(%err, "couldn't save workspace state");
    }
}

/// Arguments for `wt.exe` to open a new tab in the current window.
pub fn wt_new_tab_args(name: &str, workspace: &Workspace) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "-w".into(),
        "0".into(),
        "new-tab".into(),
        "--startingDirectory".into(),
        workspace.dir.clone().into_os_string(),
        "--title".into(),
        workspace.label(name).into(),
        "--suppressApplicationTitle".into(),
    ];
    if let Some(rgb) = workspace.rgb() {
        args.push("--tabColor".into());
        args.push(rgb.hex().into());
    }
    args
}

/// The shell to start: `[tui] shell` from the config if set, otherwise
/// `%COMSPEC%` on Windows and `$SHELL` elsewhere.
pub fn shell_program(config: &Config, paths: &Paths) -> Result<PathBuf> {
    if let Some(shell) = &config.tui.shell {
        let as_path = PathBuf::from(shell);
        if as_path.is_absolute() {
            ensure!(
                as_path.is_file(),
                "shell {shell:?} (from [tui] shell) doesn't exist"
            );
            return Ok(as_path);
        }
        return detect::find_binary(shell, paths)
            .with_context(|| format!("shell {shell:?} (from [tui] shell) isn't on PATH"));
    }
    let fallback = if cfg!(windows) {
        std::env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into())
    } else {
        std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into())
    };
    let fallback = PathBuf::from(fallback);
    if fallback.is_absolute() {
        return Ok(fallback);
    }
    let name = fallback.to_string_lossy().into_owned();
    detect::find_binary(&name, paths).with_context(|| format!("shell {name:?} isn't on PATH"))
}

/// Make `dir` absolute (relative to `cwd`) and check it is a folder.
fn existing_dir(cwd: &Path, dir: &Path) -> Result<PathBuf> {
    let joined = cwd.join(dir);
    ensure!(joined.is_dir(), "{} is not a folder", joined.display());
    let canonical = joined
        .canonicalize()
        .with_context(|| format!("resolving {}", joined.display()))?;
    Ok(paths::strip_verbatim(canonical))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, Paths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        std::fs::create_dir_all(tmp.path().join("projects/api")).unwrap();
        (tmp, paths)
    }

    fn options(dir: &str) -> WorkspaceOptions {
        WorkspaceOptions {
            dir: Some(PathBuf::from(dir)),
            icon: Some("🚀".into()),
            color: Some("blue".into()),
            ..WorkspaceOptions::default()
        }
    }

    #[test]
    fn add_stores_an_absolute_existing_folder() {
        let (tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        let config = Config::load(&paths.config_file()).unwrap();
        let ws = config.workspace("api").unwrap();
        assert!(ws.dir.is_absolute());
        assert!(!ws.dir.to_string_lossy().starts_with(r"\\?\"));
        assert_eq!(
            ws.dir.canonicalize().unwrap(),
            tmp.path().join("projects/api").canonicalize().unwrap()
        );
    }

    #[test]
    fn add_rejects_missing_folders_and_duplicate_names() {
        let (_tmp, paths) = setup();
        assert!(add(&paths, "x", options("does/not/exist")).is_err());
        add(&paths, "api", options("projects/api")).unwrap();
        assert!(add(&paths, "api", options("projects/api")).is_err());
    }

    #[test]
    fn several_workspaces_can_share_a_folder() {
        let (_tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        add(&paths, "api-review", options("projects/api")).unwrap();
        let config = Config::load(&paths.config_file()).unwrap();
        assert_eq!(
            config.workspace("api").unwrap().dir,
            config.workspace("api-review").unwrap().dir
        );
    }

    #[test]
    fn set_changes_and_clears_icon_and_color() {
        let (_tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        set(
            &paths,
            "api",
            SetOptions {
                color: Some("#ff0000".into()),
                clear_icon: true,
                ..SetOptions::default()
            },
        )
        .unwrap();
        let config = Config::load(&paths.config_file()).unwrap();
        let ws = config.workspace("api").unwrap();
        assert_eq!(ws.icon, None);
        assert_eq!(ws.color.as_deref(), Some("#ff0000"));
    }

    #[test]
    fn set_rejects_a_bad_color_and_keeps_the_old_one() {
        let (_tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        let result = set(
            &paths,
            "api",
            SetOptions {
                color: Some("sparkly".into()),
                ..SetOptions::default()
            },
        );
        assert!(result.is_err());
        let config = Config::load(&paths.config_file()).unwrap();
        assert_eq!(
            config.workspace("api").unwrap().color.as_deref(),
            Some("blue")
        );
    }

    fn pane(text: &str) -> Launch {
        text.parse().unwrap()
    }

    fn panes(texts: &[&str]) -> Vec<Launch> {
        texts.iter().map(|text| pane(text)).collect()
    }

    fn saved(paths: &Paths, name: &str) -> Workspace {
        Config::load(&paths.config_file())
            .unwrap()
            .workspace(name)
            .unwrap()
            .clone()
    }

    fn add_profile(paths: &Paths, name: &str, tool: crate::adapters::ToolId) {
        let mut file = ConfigFile::open(&paths.config_file()).unwrap();
        file.set_profile(name, &crate::config::Profile::new(tool))
            .unwrap();
        file.save().unwrap();
    }

    fn with_layout(layout: Option<Layout>, texts: &[&str]) -> WorkspaceOptions {
        WorkspaceOptions {
            layout,
            panes: panes(texts),
            ..options("projects/api")
        }
    }

    #[test]
    fn create_saves_a_layout_and_its_panes() {
        let (_tmp, paths) = setup();
        add_profile(&paths, "work", crate::adapters::ToolId::Claude);
        let layout = Some(Layout::MainSide);
        create(
            &paths,
            "api",
            with_layout(layout, &["claude:work", "shell", "gemini"]),
        )
        .unwrap();
        let ws = saved(&paths, "api");
        assert_eq!(ws.layout, layout);
        assert_eq!(ws.panes, panes(&["claude:work", "shell", "gemini"]));

        // Only shells: the layout alone is stored.
        create(&paths, "grid", with_layout(Some(Layout::Grid), &[])).unwrap();
        let ws = saved(&paths, "grid");
        assert_eq!((ws.layout, ws.panes.len()), (Some(Layout::Grid), 0));
        assert_eq!(ws.pane_launches().len(), 4);

        // One plain shell is the same as no layout.
        for (i, texts) in [&[][..], &["shell"][..]].into_iter().enumerate() {
            let name = format!("plain{i}");
            create(&paths, &name, with_layout(Some(Layout::Single), texts)).unwrap();
            assert!(!saved(&paths, &name).has_layout());
        }

        // A single pane that runs a CLI is kept, even without --layout.
        create(&paths, "solo", with_layout(None, &["codex"])).unwrap();
        let ws = saved(&paths, "solo");
        assert_eq!(ws.layout, Some(Layout::Single));
        assert_eq!(ws.pane_launches(), panes(&["codex"]));
    }

    #[test]
    fn create_checks_pane_count_and_profiles() {
        let (_tmp, paths) = setup();
        add_profile(&paths, "home", crate::adapters::ToolId::Gemini);
        let cases = [
            (
                Some(Layout::Grid),
                &["shell", "shell"][..],
                "has 4 panes, but 2 were given",
            ),
            (
                None,
                &["claude", "shell"][..],
                "single layout (1 pane) has 1 pane",
            ),
            (
                Some(Layout::Columns),
                &["claude:nope", "shell"][..],
                "pane 1: no profile named \"nope\"",
            ),
            (
                Some(Layout::Rows),
                &["shell", "claude:home"][..],
                "profile \"home\" is for gemini, not claude",
            ),
        ];
        for (layout, texts, expected) in cases {
            let err = create(&paths, "api", with_layout(layout, texts))
                .err()
                .expect("should be refused");
            let err = format!("{err:#}");
            assert!(err.contains(expected), "{err}");
        }
        assert!(
            Config::load(&paths.config_file())
                .unwrap()
                .workspaces
                .is_empty()
        );
    }

    #[test]
    fn update_changes_and_clears_the_layout() {
        let (_tmp, paths) = setup();
        add_profile(&paths, "work", crate::adapters::ToolId::Claude);
        add(&paths, "api", options("projects/api")).unwrap();
        let change = |options: SetOptions| update(&paths, "api", options);

        // A layout without panes: all shells.
        change(SetOptions {
            layout: Some(Layout::Columns),
            ..SetOptions::default()
        })
        .unwrap();
        let ws = saved(&paths, "api");
        assert_eq!(ws.layout, Some(Layout::Columns));
        assert_eq!(ws.pane_launches(), panes(&["shell", "shell"]));

        // Panes without a layout keep the current one, and must fit it.
        change(SetOptions {
            panes: Some(panes(&["claude:work", "shell"])),
            ..SetOptions::default()
        })
        .unwrap();
        assert_eq!(saved(&paths, "api").layout, Some(Layout::Columns));
        let err = change(SetOptions {
            panes: Some(panes(&["claude", "shell", "gemini"])),
            ..SetOptions::default()
        })
        .unwrap_err();
        assert!(
            err.to_string().contains("has 2 panes, but 3 were given"),
            "{err}"
        );

        // Other changes leave the layout alone.
        change(SetOptions {
            color: Some("red".into()),
            ..SetOptions::default()
        })
        .unwrap();
        let ws = saved(&paths, "api");
        assert_eq!(ws.panes, panes(&["claude:work", "shell"]));

        // A new layout without panes resets them to shells.
        change(SetOptions {
            layout: Some(Layout::Grid),
            ..SetOptions::default()
        })
        .unwrap();
        let ws = saved(&paths, "api");
        assert_eq!((ws.layout, ws.panes.len()), (Some(Layout::Grid), 0));

        // Back to one plain shell, either way.
        change(SetOptions {
            clear_layout: true,
            ..SetOptions::default()
        })
        .unwrap();
        assert!(!saved(&paths, "api").has_layout());
        change(SetOptions {
            layout: Some(Layout::Rows),
            ..SetOptions::default()
        })
        .unwrap();
        change(SetOptions {
            layout: Some(Layout::Single),
            panes: Some(panes(&["shell"])),
            ..SetOptions::default()
        })
        .unwrap();
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(
            !text.contains("layout") && !text.contains("panes"),
            "{text}"
        );
    }

    #[test]
    fn a_removed_profile_does_not_break_the_workspace() {
        let (_tmp, paths) = setup();
        add_profile(&paths, "work", crate::adapters::ToolId::Claude);
        create(
            &paths,
            "api",
            with_layout(Some(Layout::Columns), &["claude:work", "shell"]),
        )
        .unwrap();
        crate::profiles::remove(&paths, "work").unwrap();

        // Loading still works, and so do changes that keep that pane as it is,
        // like the window saving the whole form again.
        update(
            &paths,
            "api",
            SetOptions {
                clear_icon: true,
                layout: Some(Layout::Columns),
                panes: Some(panes(&["claude:work", "codex"])),
                ..SetOptions::default()
            },
        )
        .unwrap();
        assert_eq!(saved(&paths, "api").panes, panes(&["claude:work", "codex"]));

        // Naming the missing profile in a new place is still an error.
        let moved = SetOptions {
            panes: Some(panes(&["shell", "claude:work"])),
            ..SetOptions::default()
        };
        assert!(update(&paths, "api", moved).is_err());
    }

    fn commands(remove: &[&str], save: &[(&str, &str)]) -> SetOptions {
        SetOptions {
            remove_commands: remove.iter().map(|name| (*name).to_owned()).collect(),
            commands: save
                .iter()
                .map(|(name, line)| ((*name).to_owned(), (*line).to_owned()))
                .collect(),
            ..SetOptions::default()
        }
    }

    fn saved_commands(paths: &Paths) -> Vec<(String, String)> {
        saved(paths, "api").commands.into_iter().collect()
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        commands(&[], expected).commands
    }

    #[test]
    fn a_command_is_saved_changed_and_removed() {
        let (_tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        let before = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(!before.contains("commands"), "{before}");

        let change = |options: SetOptions| update(&paths, "api", options);
        change(commands(
            &[],
            &[("test", " npm test "), ("dev", "npm run dev")],
        ))
        .unwrap();
        assert_eq!(
            saved_commands(&paths),
            pairs(&[("dev", "npm run dev"), ("test", "npm test")])
        );

        // The same name again changes it; taking one away and saving the line
        // under another name renames it. Other changes leave them alone.
        change(commands(&[], &[("dev", "npm start -- --port=80")])).unwrap();
        change(commands(&["test"], &[("unit", "npm test")])).unwrap();
        change(SetOptions {
            color: Some("red".into()),
            ..SetOptions::default()
        })
        .unwrap();
        assert_eq!(
            saved_commands(&paths),
            pairs(&[("dev", "npm start -- --port=80"), ("unit", "npm test")])
        );

        // Without any left, the config is what it was, so an older cliws can read it again.
        change(commands(&["dev", "unit"], &[])).unwrap();
        change(SetOptions {
            color: Some("blue".into()),
            ..SetOptions::default()
        })
        .unwrap();
        let after = std::fs::read_to_string(paths.config_file()).unwrap();
        assert_eq!(after, before);
    }

    /// What `ws set` gets for `--layout L --pane P...`.
    fn layout_of(layout: Layout, texts: &[&str]) -> SetOptions {
        SetOptions {
            layout: Some(layout),
            panes: Some(panes(texts)),
            ..SetOptions::default()
        }
    }

    #[test]
    fn a_layout_runs_a_command_of_its_workspace() {
        let (_tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        update(&paths, "api", commands(&[], &[("dev", "npm run dev")])).unwrap();
        update(
            &paths,
            "api",
            layout_of(Layout::Columns, &["claude", "run:dev"]),
        )
        .unwrap();
        let ws = saved(&paths, "api");
        assert_eq!(ws.layout, Some(Layout::Columns));
        assert_eq!(ws.pane_launches(), panes(&["claude", "run:dev"]));
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(text.contains(r#"panes = ["claude", "run:dev"]"#), "{text}");
    }

    #[test]
    fn a_layout_takes_only_commands_the_workspace_has() {
        let (_tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        update(&paths, "api", commands(&[], &[("dev", "npm run dev")])).unwrap();
        update(
            &paths,
            "api",
            layout_of(Layout::Columns, &["run:dev", "shell"]),
        )
        .unwrap();
        let before = std::fs::read_to_string(paths.config_file()).unwrap();

        let err = update(
            &paths,
            "api",
            layout_of(Layout::MainSide, &["run:dev", "shell", "run:test"]),
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains(r#"workspace "api", pane 3: no command named "test""#),
            "{err}"
        );
        // Another workspace's command is none of its own, and a new workspace has none yet.
        let new = with_layout(Some(Layout::Rows), &["shell", "run:dev"]);
        let err = create(&paths, "web", new).err().unwrap().to_string();
        assert!(
            err.contains(r#"workspace "web", pane 2: no command named "dev""#),
            "{err}"
        );
        let after = std::fs::read_to_string(paths.config_file()).unwrap();
        assert_eq!(after, before);

        // Saved in the same call, it's there.
        update(
            &paths,
            "api",
            SetOptions {
                commands: pairs(&[("test", "npm test")]),
                ..layout_of(Layout::Rows, &["run:test", "run:dev"])
            },
        )
        .unwrap();
        let ws = saved(&paths, "api");
        assert_eq!(ws.panes, panes(&["run:test", "run:dev"]));
    }

    #[test]
    fn a_new_workspace_can_have_commands_and_a_layout_that_runs_them() {
        let (_tmp, paths) = setup();
        let with_commands = |save: &[(&str, &str)]| WorkspaceOptions {
            commands: pairs(save),
            ..with_layout(Some(Layout::Columns), &["claude", "run:dev"])
        };
        let created = create(&paths, "api", with_commands(&[(" dev ", " npm run dev ")])).unwrap();
        assert_eq!(saved_commands(&paths), pairs(&[("dev", "npm run dev")]));
        assert_eq!(saved(&paths, "api"), created.workspace);
        assert_eq!(created.workspace.panes, panes(&["claude", "run:dev"]));

        // The same rules as for one that is there already, and nothing is saved.
        let before = std::fs::read_to_string(paths.config_file()).unwrap();
        for (save, why) in [
            (("dev", "claude -c"), "starts claude"),
            (("dev", "deploy --token=hunter2"), "\"--to...\" looks like"),
            (("test", "npm test"), "pane 2: no command named \"dev\""),
        ] {
            let err = create(&paths, "web", with_commands(&[save])).err().unwrap();
            assert!(err.to_string().contains(why), "{err}");
        }
        let after = std::fs::read_to_string(paths.config_file()).unwrap();
        assert_eq!(after, before);
    }

    #[test]
    fn a_command_that_a_layout_runs_is_not_removed() {
        let (_tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        let change = |options: SetOptions| update(&paths, "api", options);
        change(SetOptions {
            commands: pairs(&[("dev", "npm run dev"), ("test", "npm test")]),
            ..layout_of(Layout::MainSide, &["run:dev", "run:test", "run:dev"])
        })
        .unwrap();

        let before = std::fs::read_to_string(paths.config_file()).unwrap();
        let refused = |options: SetOptions, why: &str| {
            let err = change(options).unwrap_err().to_string();
            assert!(err.contains(why), "{err}");
            let after = std::fs::read_to_string(paths.config_file()).unwrap();
            assert_eq!(after, before);
        };
        refused(
            commands(&["test"], &[]),
            r#"workspace "api": command "test" can't be removed, because pane 2 of its layout runs it"#,
        );
        refused(
            commands(&["dev"], &[]),
            "because panes 1 and 3 of its layout run it",
        );
        // Under another name it would be gone for the layout too.
        refused(commands(&["test"], &[("unit", "npm test")]), "pane 2 of");

        // Taken out of the layout first, or in the same call, it goes.
        change(SetOptions {
            remove_commands: vec!["test".into()],
            commands: pairs(&[("unit", "npm test")]),
            ..layout_of(Layout::Columns, &["run:dev", "run:unit"])
        })
        .unwrap();
        // Removing one and saving it again only changes its line.
        change(commands(&["dev"], &[("dev", "npm start")])).unwrap();
        let ws = saved(&paths, "api");
        assert_eq!(ws.panes, panes(&["run:dev", "run:unit"]));
        assert_eq!(
            saved_commands(&paths),
            pairs(&[("dev", "npm start"), ("unit", "npm test")])
        );
        change(SetOptions {
            clear_layout: true,
            ..commands(&["dev", "unit"], &[])
        })
        .unwrap();
        let ws = saved(&paths, "api");
        assert!(!ws.has_layout() && ws.commands.is_empty(), "{ws:?}");
    }

    #[test]
    fn a_command_taken_out_of_the_config_by_hand_does_not_break_the_layout() {
        let (_tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        let both = SetOptions {
            commands: pairs(&[("dev", "npm run dev")]),
            ..layout_of(Layout::Columns, &["run:dev", "shell"])
        };
        update(&paths, "api", both).unwrap();
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        let without = text.replace("dev = \"npm run dev\"\n", "");
        assert_ne!(without, text);
        std::fs::write(paths.config_file(), without).unwrap();

        // Like the window saving the whole form again.
        update(
            &paths,
            "api",
            SetOptions {
                clear_icon: true,
                ..layout_of(Layout::Columns, &["run:dev", "claude"])
            },
        )
        .unwrap();
        let ws = saved(&paths, "api");
        assert_eq!((ws.icon, ws.panes), (None, panes(&["run:dev", "claude"])));
        // In a new place it has to exist.
        let moved = layout_of(Layout::Columns, &["claude", "run:dev"]);
        assert!(update(&paths, "api", moved).is_err());
    }

    #[test]
    fn a_layout_and_its_commands_stay_with_the_workspace() {
        let (_tmp, paths) = setup();
        add(&paths, "docs", options("projects/api")).unwrap();
        let others = std::fs::read_to_string(paths.config_file()).unwrap();
        add(&paths, "api", options("projects/api")).unwrap();
        let both = SetOptions {
            commands: pairs(&[("dev", "npm run dev")]),
            ..layout_of(Layout::Columns, &["run:dev", "shell"])
        };
        update(&paths, "api", both).unwrap();

        rename(&paths, "api", "site").unwrap();
        let ws = saved(&paths, "site");
        assert_eq!(ws.panes, panes(&["run:dev", "shell"]));
        let config = Config::load(&paths.config_file()).unwrap();
        assert_eq!(config.command("site", "dev").unwrap(), "npm run dev");
        // Still in use, under the new name too.
        assert!(update(&paths, "site", commands(&["dev"], &[])).is_err());

        // Removing the workspace takes both with it, without asking to change the layout first.
        remove(&paths, "site").unwrap();
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert_eq!(text, others);
    }

    #[test]
    fn removing_a_command_that_is_not_there_changes_nothing() {
        let (_tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        update(&paths, "api", commands(&[], &[("dev", "npm run dev")])).unwrap();
        let both = commands(&["dve"], &[("test", "npm test")]);
        let err = update(&paths, "api", both).unwrap_err().to_string();
        assert!(
            err.contains(r#"workspace "api" has no command "dve""#),
            "{err}"
        );
        assert_eq!(saved_commands(&paths), pairs(&[("dev", "npm run dev")]));
    }

    #[test]
    fn saving_commands_keeps_the_comments_and_the_order_of_the_config() {
        let (tmp, paths) = setup();
        let dir = tmp.path().join("projects/api").display().to_string();
        let write = |text: &str| {
            std::fs::create_dir_all(paths.config_file().parent().unwrap()).unwrap();
            std::fs::write(paths.config_file(), text.replace("DIR", &dir)).unwrap();
        };
        let read = || {
            std::fs::read_to_string(paths.config_file())
                .unwrap()
                .replace(&dir, "DIR")
        };
        write(
            "# mine\n[workspaces.web]\ndir = 'DIR'\n\n[workspaces.api] # the API\ncolor = \"red\"\n\
             dir = 'DIR'\n\n# at work\n[profiles.work]\ntool = \"claude\"\n",
        );

        let save = commands(&[], &[("dev", "npm run dev"), ("say", r#"echo "a b""#)]);
        update(&paths, "api", save).unwrap();
        assert_eq!(
            read(),
            "# mine\n[workspaces.web]\ndir = 'DIR'\n\n[workspaces.api] # the API\ncolor = \"red\"\n\
             dir = 'DIR'\n\n[workspaces.api.commands]\ndev = \"npm run dev\"\nsay = 'echo \"a b\"'\n\n\
             # at work\n[profiles.work]\ntool = \"claude\"\n"
        );

        // Written by hand: the order and the comments of the others stay.
        write(
            "[workspaces.api]\ndir = 'DIR'\n\n# start these first\n[workspaces.api.commands]\n\
             web = \"npm run dev\" # port 80\n# slow\ntest = \"npm test\"\nold = \"x\"\n",
        );
        update(&paths, "api", commands(&["old"], &[("test", "npm t")])).unwrap();
        assert_eq!(
            read(),
            "[workspaces.api]\ndir = 'DIR'\n\n# start these first\n[workspaces.api.commands]\n\
             web = \"npm run dev\" # port 80\n# slow\ntest = \"npm t\"\n"
        );

        // The same on one line.
        write(
            "[workspaces.api]\ndir = 'DIR'\n# mine\n\
             commands = { web = \"npm run dev\", old = \"x\" } # port 80\n",
        );
        update(&paths, "api", commands(&["old"], &[("test", "npm t")])).unwrap();
        let text = read();
        assert!(text.contains("# mine\ncommands = { web = "), "{text}");
        assert!(text.ends_with("} # port 80\n"), "{text}");
        assert_eq!(
            saved_commands(&paths),
            pairs(&[("test", "npm t"), ("web", "npm run dev")])
        );
    }

    #[test]
    fn rename_and_remove() {
        let (tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        rename(&paths, "api", "backend").unwrap();
        remove(&paths, "backend").unwrap();
        assert!(
            Config::load(&paths.config_file())
                .unwrap()
                .workspaces
                .is_empty()
        );
        assert!(
            tmp.path().join("projects/api").is_dir(),
            "folder must survive"
        );
    }

    #[test]
    fn recent_state_follows_add_rename_and_remove() {
        let (_tmp, paths) = setup();
        add(&paths, "api", options("projects/api")).unwrap();
        let used = |name: &str| State::load(&paths.state_file()).last_used(name);
        assert!(used("api").is_some(), "adding counts as using");

        rename(&paths, "api", "backend").unwrap();
        assert!(used("api").is_none());
        assert!(used("backend").is_some());

        remove(&paths, "backend").unwrap();
        assert!(used("backend").is_none());
    }

    #[test]
    fn wt_args_carry_title_dir_and_tab_color() {
        let mut ws = Workspace::new(PathBuf::from("D:/work/api"));
        ws.icon = Some("🚀".into());
        ws.color = Some("blue".into());
        let args = wt_new_tab_args("api", &ws);
        let text: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(&text[..3], ["-w", "0", "new-tab"]);
        let after = |flag: &str| {
            let i = text.iter().position(|a| a == flag).unwrap();
            text[i + 1].clone()
        };
        assert_eq!(after("--startingDirectory"), "D:/work/api");
        assert_eq!(after("--title"), "🚀 api");
        assert_eq!(after("--tabColor"), "#3b82f6");
    }

    #[test]
    fn wt_args_skip_tab_color_when_unset() {
        let ws = Workspace::new(PathBuf::from("D:/work/api"));
        let args = wt_new_tab_args("api", &ws);
        assert!(!args.iter().any(|a| a == "--tabColor"));
    }
}
