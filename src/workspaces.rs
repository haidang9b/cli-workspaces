//! `termdock ws ...`: saved folders with a name, icon and color.
//!
//! A workspace only remembers a folder. Opening one starts a plain shell
//! there; it never starts an AI CLI. Removing one never touches the folder.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use anyhow::{Context, Result, ensure};
use unicode_width::UnicodeWidthStr;

use crate::color;
use crate::config::{Config, ConfigFile, Workspace, validate_workspace_name};
use crate::detect;
use crate::git;
use crate::icon;
use crate::launcher;
use crate::paths::{self, Paths};
use crate::state::{self, State};
use crate::term;

pub fn list(paths: &Paths) -> Result<()> {
    let config = Config::load(&paths.config_file())?;
    if config.workspaces.is_empty() {
        println!("No workspaces yet. Save the current folder with `termdock ws add <name>`.");
        return Ok(());
    }
    let git = detect::find_binary("git", paths);
    let state = State::load(&paths.state_file());
    let now = state::now();
    let order = state.most_recent_first(config.workspaces.keys().map(String::as_str));
    let rows: Vec<Row> = thread::scope(|scope| {
        let handles: Vec<_> = order
            .iter()
            .filter_map(|name| config.workspaces.get_key_value(*name))
            .map(|(name, ws)| {
                let git = git.as_deref();
                let used = state::ago(state.last_used(name), now);
                scope.spawn(move || Row {
                    name,
                    ws,
                    used,
                    git: GitColumns::read(git, &ws.dir),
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
    let width =
        |text: &dyn Fn(&Row) -> String| rows.iter().map(|row| text(row).width()).max().unwrap_or(0);
    let label_w = width(&|row| row.ws.label(row.name));
    let used_w = width(&|row| row.used.clone());
    let repo_w = width(&|row| row.git.repo.clone());
    let status_w = width(&|row| row.git.status.clone());
    for row in &rows {
        let label = row.ws.label(row.name);
        println!(
            "{}  {}  {}  {}  {}",
            pad(&painted_label(row.name, row.ws, on), label.width(), label_w),
            pad(&row.used, row.used.width(), used_w),
            pad(&row.git.repo, row.git.repo.width(), repo_w),
            pad(&row.git.status, row.git.status.width(), status_w),
            row.ws.dir.display()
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
    println!("  folder     {}", ws.dir.display());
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

/// `text` followed by spaces up to `target` screen cells. `width` is the
/// width of `text` as shown, which excludes any color codes in it.
fn pad(text: &str, width: usize, target: usize) -> String {
    format!("{text}{}", " ".repeat(target.saturating_sub(width)))
}

/// Icon and name in the workspace's color.
fn painted_label(name: &str, ws: &Workspace, on: bool) -> String {
    term::paint(&ws.label(name), ws.rgb(), on)
}

struct Row<'a> {
    name: &'a str,
    ws: &'a Workspace,
    used: String,
    git: GitColumns,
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

pub struct WorkspaceOptions {
    pub dir: Option<PathBuf>,
    pub icon: Option<String>,
    pub color: Option<String>,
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
        "workspace {name:?} already exists; change it with `termdock ws set {name} ...` \
         or pick another name"
    );
    let dir = existing_dir(&paths.cwd, options.dir.as_deref().unwrap_or(Path::new(".")))?;
    let mut workspace = Workspace::new(dir);
    workspace.icon = options.icon;
    workspace.color = options.color;

    let mut file = ConfigFile::open(&paths.config_file())?;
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

pub struct SetOptions {
    pub dir: Option<PathBuf>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub clear_icon: bool,
    pub clear_color: bool,
}

/// Change a workspace's folder, icon or color.
pub fn set(paths: &Paths, name: &str, options: SetOptions) -> Result<()> {
    let workspace = update(paths, name, options)?;
    println!("Updated workspace {}.", workspace.label(name));
    Ok(())
}

/// Change a workspace's folder, icon or color without printing. Shared with the desktop app.
pub fn update(paths: &Paths, name: &str, options: SetOptions) -> Result<Workspace> {
    let config = Config::load(&paths.config_file())?;
    let mut workspace = config.workspace(name)?.clone();
    if let Some(dir) = &options.dir {
        workspace.dir = existing_dir(&paths.cwd, dir)?;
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
    let mut file = ConfigFile::open(&paths.config_file())?;
    file.set_workspace(name, &workspace)?;
    file.save()?;
    Ok(workspace)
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

/// Print the folder, for scripts: `for /f "delims=" %d in ('termdock ws path api') do cd /d %d`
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
         `termdock ws set {name} --dir <DIR>`",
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
        .env("TERMDOCK_WORKSPACE", name);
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
    let path = paths.state_file();
    let mut state = State::load(&path);
    change(&mut state);
    if let Err(err) = state.save(&path) {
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
                dir: None,
                icon: None,
                color: Some("#ff0000".into()),
                clear_icon: true,
                clear_color: false,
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
                dir: None,
                icon: None,
                color: Some("sparkly".into()),
                clear_icon: false,
                clear_color: false,
            },
        );
        assert!(result.is_err());
        let config = Config::load(&paths.config_file()).unwrap();
        assert_eq!(
            config.workspace("api").unwrap().color.as_deref(),
            Some("blue")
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
