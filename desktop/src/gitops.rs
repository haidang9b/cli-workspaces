//! Commands behind the review panel's branch list and its ⋯ menu: branches,
//! the stash, merge and rebase, conflicts, tags, remotes. All of it is
//! `cli_workspaces::git`; see `review.rs` for how they run. What rewrites or
//! throws away lines of a file goes through `cli_workspaces::files`, which
//! leaves the CLIs' own files alone.
//!
//! Every command that changes something runs because the user clicked it.

use std::path::Path;

use cli_workspaces::detect;
use cli_workspaces::files;
use cli_workspaces::git::{
    Branches, Carry, Git, GitError, Keep, OperationKind, Outcome, Part, PartAction, Pulled, Stash,
    StashFiles, StashWhat, Step, Switched, Target,
};
use tauri::State;

use crate::api::{Desktop, Reply, fail};
use crate::review::{in_guarded_repo, in_repo};

/// What can be checked out, and the remotes.
#[tauri::command]
pub async fn git_branches(desk: State<'_, Desktop>, dir: String) -> Reply<Branches> {
    in_repo(desk, dir, Git::branches).await
}

/// Check out `target`, or a new branch `create` that starts there.
#[tauri::command]
pub async fn git_switch(
    desk: State<'_, Desktop>,
    dir: String,
    target: Target,
    create: Option<String>,
    carry: Carry,
) -> Reply<Switched> {
    in_repo(desk, dir, move |git| {
        git.switch(&target, create.as_deref(), carry)
    })
    .await
}

#[tauri::command]
pub async fn git_rename_branch(
    desk: State<'_, Desktop>,
    dir: String,
    from: String,
    to: String,
) -> Reply<()> {
    in_repo(desk, dir, move |git| git.rename_branch(&from, &to)).await
}

#[tauri::command]
pub async fn git_delete_branch(desk: State<'_, Desktop>, dir: String, name: String) -> Reply<()> {
    in_repo(desk, dir, move |git| git.delete_branch(&name)).await
}

/// Delete `name` (`origin/feat`) on its remote. The window asks first.
#[tauri::command]
pub async fn git_delete_remote_branch(
    desk: State<'_, Desktop>,
    dir: String,
    name: String,
) -> Reply<()> {
    in_repo(desk, dir, move |git| git.delete_remote_branch(&name)).await
}

/// Pull, then push.
#[tauri::command]
pub async fn git_sync(desk: State<'_, Desktop>, dir: String) -> Reply<Pulled> {
    in_repo(desk, dir, Git::sync).await
}

/// Take back the last commit. Returns its message.
#[tauri::command]
pub async fn git_undo_commit(desk: State<'_, Desktop>, dir: String, id: String) -> Reply<String> {
    in_repo(desk, dir, move |git| git.undo_commit(&id)).await
}

/// Stage, unstage or discard some lines of a file. The window asks before a discard.
#[tauri::command]
pub async fn git_apply_part(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
    part: Part,
    action: PartAction,
) -> Reply<()> {
    in_guarded_repo(desk, dir, move |root, git| {
        files::apply_part(root, git, &path, &part, action)
    })
    .await
}

#[tauri::command]
pub async fn git_stashes(desk: State<'_, Desktop>, dir: String) -> Reply<Vec<Stash>> {
    in_repo(desk, dir, Git::stashes).await
}

#[tauri::command]
pub async fn git_stash_files(
    desk: State<'_, Desktop>,
    dir: String,
    id: String,
) -> Reply<StashFiles> {
    in_repo(desk, dir, move |git| git.stash_files(&id)).await
}

#[tauri::command]
pub async fn git_stash(
    desk: State<'_, Desktop>,
    dir: String,
    message: String,
    what: StashWhat,
) -> Reply<String> {
    in_repo(desk, dir, move |git| git.stash(&message, what)).await
}

/// Apply a stash, and take it off the list with `drop`.
#[tauri::command]
pub async fn git_unstash(
    desk: State<'_, Desktop>,
    dir: String,
    id: String,
    drop: bool,
) -> Reply<Outcome> {
    in_repo(desk, dir, move |git| git.unstash(&id, drop)).await
}

/// Take stashes off the list. The window asks first.
#[tauri::command]
pub async fn git_drop_stashes(
    desk: State<'_, Desktop>,
    dir: String,
    ids: Vec<String>,
) -> Reply<()> {
    tracing::info!(count = ids.len(), "dropping stashes");
    in_repo(desk, dir, move |git| git.drop_stashes(&ids)).await
}

#[tauri::command]
pub async fn git_merge(desk: State<'_, Desktop>, dir: String, target: Target) -> Reply<Outcome> {
    in_repo(desk, dir, move |git| git.merge(&target)).await
}

/// How many pushed commits a rebase onto `target` would make anew.
#[tauri::command]
pub async fn git_rebase_rewrites(
    desk: State<'_, Desktop>,
    dir: String,
    target: Target,
) -> Reply<u32> {
    in_repo(desk, dir, move |git| git.rebase_rewrites(&target)).await
}

#[tauri::command]
pub async fn git_rebase(desk: State<'_, Desktop>, dir: String, target: Target) -> Reply<Outcome> {
    in_repo(desk, dir, move |git| git.rebase(&target)).await
}

#[tauri::command]
pub async fn git_cherry_pick(desk: State<'_, Desktop>, dir: String, id: String) -> Reply<Outcome> {
    in_repo(desk, dir, move |git| git.cherry_pick(&id)).await
}

#[tauri::command]
pub async fn git_revert(desk: State<'_, Desktop>, dir: String, id: String) -> Reply<Outcome> {
    in_repo(desk, dir, move |git| git.revert(&id)).await
}

/// Go on with an unfinished merge, rebase or the like, or end it.
#[tauri::command]
pub async fn git_step(
    desk: State<'_, Desktop>,
    dir: String,
    kind: OperationKind,
    step: Step,
) -> Reply<Outcome> {
    in_repo(desk, dir, move |git| git.step(kind, step)).await
}

/// Settle the conflict that starts on `line`.
#[tauri::command]
pub async fn git_settle_conflict(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
    line: u32,
    keep: Keep,
    stamp: String,
) -> Reply<()> {
    in_guarded_repo(desk, dir, move |root, git| {
        files::settle_conflict(root, git, &path, line, keep, &stamp)
    })
    .await
}

/// Take one side for a whole file. The window asks first.
#[tauri::command]
pub async fn git_settle_file(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
    keep: Keep,
) -> Reply<()> {
    in_guarded_repo(desk, dir, move |root, git| {
        files::settle_file(root, git, &path, keep)
    })
    .await
}

/// Make a tag at the commit `at`, or at what is checked out.
#[tauri::command]
pub async fn git_add_tag(
    desk: State<'_, Desktop>,
    dir: String,
    name: String,
    message: String,
    at: Option<String>,
) -> Reply<()> {
    in_repo(desk, dir, move |git| {
        git.add_tag(&name, &message, at.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn git_delete_tag(desk: State<'_, Desktop>, dir: String, name: String) -> Reply<()> {
    in_repo(desk, dir, move |git| git.delete_tag(&name)).await
}

#[tauri::command]
pub async fn git_push_tag(
    desk: State<'_, Desktop>,
    dir: String,
    remote: String,
    name: String,
) -> Reply<()> {
    in_repo(desk, dir, move |git| git.push_tag(&remote, &name)).await
}

/// Delete a tag on `remote`. The window asks first.
#[tauri::command]
pub async fn git_delete_remote_tag(
    desk: State<'_, Desktop>,
    dir: String,
    remote: String,
    name: String,
) -> Reply<()> {
    in_repo(desk, dir, move |git| git.delete_remote_tag(&remote, &name)).await
}

/// Add a remote and fetch from it.
#[tauri::command]
pub async fn git_add_remote(
    desk: State<'_, Desktop>,
    dir: String,
    name: String,
    url: String,
) -> Reply<()> {
    in_repo(desk, dir, move |git| git.add_remote(&name, &url)).await
}

#[tauri::command]
pub async fn git_remove_remote(desk: State<'_, Desktop>, dir: String, name: String) -> Reply<()> {
    in_repo(desk, dir, move |git| git.remove_remote(&name)).await
}

/// Make `dir` a repository.
#[tauri::command]
pub async fn git_init(desk: State<'_, Desktop>, dir: String) -> Reply<()> {
    let bin =
        detect::find_binary("git", &desk.paths).ok_or_else(|| fail(GitError::NotInstalled))?;
    tauri::async_runtime::spawn_blocking(move || Git::init(&bin, Path::new(&dir)))
        .await
        .map_err(fail)?
        .map_err(fail)
}
