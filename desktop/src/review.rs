//! Commands of the review panel: what changed, diffs, history, and the git
//! actions behind its buttons. All of it is `cli_workspaces::git`, and
//! `cli_workspaces::files` for what shows or changes a file; this file only
//! runs it off the main thread and turns errors into text.
//!
//! Every command that changes something runs because the user clicked it.
//! Nothing here touches a session.

use std::path::{Path, PathBuf};

use cli_workspaces::config::{Config, validate_workspace_name};
use cli_workspaces::detect;
use cli_workspaces::files::{self, Copied, FilesError, Root, ToCopy};
use cli_workspaces::git::{
    Bases, Changes, CommitDetail, CommitOptions, Committed, FileChange, FileDiff, Git, GitError,
    History, NewWorktree, Pulled, Pushed, Source, Worktrees,
};
use cli_workspaces::paths::comparable;
use cli_workspaces::workspaces::{self, WorkspaceOptions};
use serde::Serialize;
use tauri::State;

use crate::api::{Desktop, Reply, fail, optional};

/// Run `work` in the repository containing `dir`, on a thread that may block.
pub(crate) async fn in_repo<T: Send + 'static>(
    desk: State<'_, Desktop>,
    dir: String,
    work: impl FnOnce(&Git) -> Result<T, GitError> + Send + 'static,
) -> Reply<T> {
    let bin =
        detect::find_binary("git", &desk.paths).ok_or_else(|| fail(GitError::NotInstalled))?;
    tauri::async_runtime::spawn_blocking(move || {
        let git = Git::open(&bin, Path::new(&dir))?;
        work(&git)
    })
    .await
    .map_err(fail)?
    .map_err(fail)
}

/// The same for what shows a file's lines or throws them away, which has to
/// know the CLIs' own files. Without the config we wouldn't know them all, so
/// then it does nothing.
pub(crate) async fn in_guarded_repo<T: Send + 'static>(
    desk: State<'_, Desktop>,
    dir: String,
    work: impl FnOnce(&Root, &Git) -> Result<T, FilesError> + Send + 'static,
) -> Reply<T> {
    let paths = desk.paths.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let bin = detect::find_binary("git", &paths).ok_or_else(|| fail(GitError::NotInstalled))?;
        let config = Config::load(&paths.config_file()).map_err(fail)?;
        let root = Root::open(Path::new(&dir), &paths, &config).map_err(fail)?;
        let git = Git::open(&bin, Path::new(&dir)).map_err(fail)?;
        work(&root, &git).map_err(fail)
    })
    .await
    .map_err(fail)?
}

/// What isn't committed yet.
#[tauri::command]
pub async fn git_changes(desk: State<'_, Desktop>, dir: String) -> Reply<Changes> {
    in_repo(desk, dir, Git::changes).await
}

/// Everything on this branch since it left `base`, uncommitted changes included.
#[tauri::command]
pub async fn git_changes_since(
    desk: State<'_, Desktop>,
    dir: String,
    base: String,
) -> Reply<Vec<FileChange>> {
    in_repo(desk, dir, move |git| git.changes_since(&base)).await
}

/// Branches to compare with.
#[tauri::command]
pub async fn git_bases(desk: State<'_, Desktop>, dir: String) -> Reply<Bases> {
    in_repo(desk, dir, Git::bases).await
}

/// One file's changes, line by line. Never a CLI's login.
#[tauri::command]
pub async fn git_diff(
    desk: State<'_, Desktop>,
    dir: String,
    source: Source,
    path: String,
    old_path: Option<String>,
) -> Reply<FileDiff> {
    in_guarded_repo(desk, dir, move |root, git| {
        files::diff(root, git, &source, &path, old_path.as_deref())
    })
    .await
}

/// The latest commits and their graph, or `None` if nothing changed since `known`.
#[tauri::command]
pub async fn git_history(
    desk: State<'_, Desktop>,
    dir: String,
    all: bool,
    limit: usize,
    known: Option<String>,
) -> Reply<Option<History>> {
    in_repo(desk, dir, move |git| {
        git.history(all, limit, known.as_deref())
    })
    .await
}

/// One commit's message and files.
#[tauri::command]
pub async fn git_commit_detail(
    desk: State<'_, Desktop>,
    dir: String,
    id: String,
) -> Reply<CommitDetail> {
    in_repo(desk, dir, move |git| git.commit_detail(&id)).await
}

#[tauri::command]
pub async fn git_stage(desk: State<'_, Desktop>, dir: String, paths: Vec<String>) -> Reply<()> {
    in_repo(desk, dir, move |git| git.stage(&paths)).await
}

#[tauri::command]
pub async fn git_unstage(desk: State<'_, Desktop>, dir: String, paths: Vec<String>) -> Reply<()> {
    in_repo(desk, dir, move |git| git.unstage(&paths)).await
}

/// Throw away unstaged changes. The window asks first.
#[tauri::command]
pub async fn git_discard(desk: State<'_, Desktop>, dir: String, paths: Vec<String>) -> Reply<()> {
    tracing::info!(files = paths.len(), dir, "discarding changes");
    in_guarded_repo(desk, dir, move |root, git| {
        files::discard_all(root, git, &paths)
    })
    .await
}

/// Commit what's staged (or everything), with the message the user wrote.
#[tauri::command]
pub async fn git_commit(
    desk: State<'_, Desktop>,
    dir: String,
    message: String,
    options: CommitOptions,
) -> Reply<Committed> {
    in_repo(desk, dir, move |git| git.commit(&message, options)).await
}

/// `remote`: where a branch goes the first time, when git can't know.
#[tauri::command]
pub async fn git_push(
    desk: State<'_, Desktop>,
    dir: String,
    remote: Option<String>,
) -> Reply<Pushed> {
    in_repo(desk, dir, move |git| git.push(remote.as_deref())).await
}

#[tauri::command]
pub async fn git_pull(desk: State<'_, Desktop>, dir: String) -> Reply<Pulled> {
    in_repo(desk, dir, Git::pull).await
}

#[tauri::command]
pub async fn git_fetch(desk: State<'_, Desktop>, dir: String, all: bool, prune: bool) -> Reply<()> {
    in_repo(desk, dir, move |git| git.fetch(all, prune)).await
}

#[tauri::command]
pub async fn git_worktrees(desk: State<'_, Desktop>, dir: String) -> Reply<Worktrees> {
    in_repo(desk, dir, Git::worktrees).await
}

#[derive(Serialize)]
pub struct AddedWorktree {
    /// Its folder.
    dir: String,
    /// The workspace saved for it, if one was asked for.
    workspace: Option<String>,
    /// What became of the files git ignores, if they were asked for.
    copied: Option<Copied>,
}

/// The files git ignores that a worktree made now would get, for the dialog.
/// `None`: the repository has no list of them.
#[tauri::command]
pub async fn worktree_files(desk: State<'_, Desktop>, dir: String) -> Reply<Option<ToCopy>> {
    in_guarded_repo(desk, dir, files::to_copy).await
}

/// Make a worktree at `path`, and save it as the workspace `workspace` if
/// given: next to the workspace `like`, with its icon and color. `copy`: with
/// the files git ignores that the repository lists. Which ones is looked up
/// here, not taken from the window.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn add_worktree(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
    branch: String,
    base: Option<String>,
    workspace: Option<String>,
    like: Option<String>,
    copy: bool,
) -> Reply<AddedWorktree> {
    let paths = desk.paths.clone();
    let workspace = optional(workspace);
    let config = Config::load(&paths.config_file()).map_err(fail)?;
    if let Some(name) = &workspace {
        // Check the name before git makes anything.
        validate_workspace_name(name).map_err(fail)?;
        if config.workspaces.contains_key(name) {
            return Err(format!("there's already a workspace named {name}"));
        }
    }
    let new = NewWorktree {
        dir: PathBuf::from(path.trim()),
        branch,
        base: optional(base),
    };
    let (made, copied) = in_guarded_repo(desk, dir, move |root, git| {
        let made = git.add_worktree(&new)?;
        let copied = copy.then(|| files::copy_to_worktree(root, git, &made));
        Ok((made, copied))
    })
    .await?;
    if let Some(done) = &copied {
        // Numbers only: a name can say what someone works on.
        tracing::info!(
            files = done.files,
            bytes = done.bytes,
            kept = done.kept,
            failed = done.failed,
            "copied files into a new worktree"
        );
    }
    if let Some(name) = &workspace {
        let like = like.and_then(|like| config.workspaces.get(&like).cloned());
        let options = WorkspaceOptions {
            dir: Some(made.clone()),
            folder: like.as_ref().and_then(|ws| ws.folder.clone()),
            icon: like.as_ref().and_then(|ws| ws.icon.clone()),
            color: like.as_ref().and_then(|ws| ws.color.clone()),
            ..WorkspaceOptions::default()
        };
        workspaces::create(&paths, name, options).map_err(|err| {
            let problem = copied.as_ref().and_then(|done| done.problem.as_deref());
            format!(
                "the worktree is ready at {}, but it couldn't be saved as a workspace: {err:#}\n{}",
                made.display(),
                problem.unwrap_or_default()
            )
            .trim_end()
            .to_owned()
        })?;
    }
    Ok(AddedWorktree {
        dir: made.display().to_string(),
        workspace,
        copied,
    })
}

/// Remove a worktree's folder (git refuses if it has uncommitted changes) and
/// forget the workspaces that point into it. Returns their names.
#[tauri::command]
pub async fn remove_worktree(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
) -> Reply<Vec<String>> {
    let paths = desk.paths.clone();
    let config = Config::load(&paths.config_file()).map_err(fail)?;
    // Compared now: once the folder is gone, it can't be resolved anymore.
    let removed = comparable(Path::new(&path));
    let inside: Vec<String> = config
        .workspaces
        .iter()
        .filter(|(_, ws)| comparable(&ws.dir).starts_with(&removed))
        .map(|(name, _)| name.clone())
        .collect();
    in_repo(desk, dir, move |git| git.remove_worktree(&path)).await?;
    for name in &inside {
        workspaces::forget(&paths, name).map_err(fail)?;
    }
    Ok(inside)
}
