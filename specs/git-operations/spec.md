# Git operations: branches, stash, merge and the rest, by clicking

Status: shipped
Milestone: M2.8 (after M2.7, before M3)
Written: 2026-12-25

Agreed in advance: the user asked for git "fully as VS Code", chose the full set, and chose to keep the rule against `--force`, `--amend` and `--no-verify`. For everything else they asked for the best decision to be taken without them, so the choices under **Decisions** are the ones to look at first.

## Problem

The review panel can stage, commit, push and pull, but there is no way to change branches. Checking one out, setting work aside for a moment, or finishing a merge with conflicts means typing git in a shell tab, next to a CLI that is using the terminal.

## What you get

Click the branch in the bottom right corner, or at the top of the review panel, and pick what to check out, as in VS Code. The panel's **⋯** menu has the rest: new, rename, delete and publish branches, stash, merge, rebase, tags, remotes, undo the last commit. When git stops halfway, the panel says what it is in the middle of and offers to continue or go back.

## Behaviors

All in the **window**.

### Branches

- **B1.** Clicking the branch in the status bar, or the branch button at the top of the review panel, opens a list to pick from: new branch, new branch from…, then local branches, remote branches and tags, the most recently used first. Typing filters it, ↑ ↓ and Enter pick. The status bar one works with the panel closed.
- **B2.** Picking a local branch checks it out. Picking a remote branch checks out the local branch that follows it, or makes one. Picking a tag or, in History, a commit, checks that out on no branch, and says so.
- **B3.** If uncommitted changes are in the way, nothing is changed and a question offers **Stash and switch** (they stay in the stash) and **Take them along** (they are put back on the other branch). If the switch fails after that, the changes are put back where they were.
- **B4.** A branch that is open in another worktree isn't checked out twice: the question offers to open that worktree.
- **B5.** Leaving a commit that is on no branch, with commits made there, asks first, because nothing would point at them anymore.
- **B6.** A new branch starts at what is checked out, or at a branch, tag or commit the user picks, and is checked out right away. It doesn't follow the branch it started from. Spaces in the name become `-`. A name git doesn't take, or one that exists, is refused and the dialog stays open.
- **B7.** A branch can be renamed and deleted. One with commits that are nowhere else isn't deleted, and the message says how to do it in a terminal. Neither is the one that is checked out.
- **B8.** A branch can be deleted on its remote, after a question.
- **B9.** Pushing a branch for the first time asks where to when there are several remotes and none is called `origin`.

### Stash

- **B10.** The ⋯ menu stashes the changes of tracked files, those and new files, or only what is staged, with an optional message. With nothing to stash it says so.
- **B11.** Stashes are listed under the changed files, newest first, with their message, branch and age. Clicking one lists its files, new ones included, and clicking a file shows its changes.
- **B12.** A stash can be applied (it stays), popped (it goes once it was applied) and, after a question, dropped. If it conflicts, the conflicts are listed and the stash stays.
- **B13.** Worktrees and terminals share one list of stashes. The one the user clicked is the one that is used, even if the list changed meanwhile; if it is gone, it says so.

### Merge, rebase and the like

- **B14.** A branch or tag can be merged into the branch that is checked out, and the branch can be rebased onto one. When that would rewrite commits that are already on the remote, it asks first and says that only a force push, which isn't offered here, could send them.
- **B15.** Pull still only moves the branch forward. When both sides have new commits it asks whether to merge or to rebase, and does nothing if the user picks neither.
- **B16.** In History, a commit can be cherry-picked, reverted, checked out, and get a branch or a tag. For a merge commit, cherry-pick and revert mean what History shows for it: what it brought into its first parent.
- **B17.** While a merge, rebase, cherry-pick or revert is unfinished, the review views say which, how far it is and how many files have conflicts, and offer **Continue** (once there are none), **Skip** where git has it, and **Abort**, which asks first. This also shows for one that was started in a terminal.
- **B18.** In a file with conflicts, each conflict can be settled by taking the current version, the incoming one, or both. A whole file can be settled with the current or the incoming version, after a question, also when one side deleted it. Nothing is written if the file changed since it was shown.

### Commits

- **B19.** Next to **Commit**, a menu commits everything, commits and pushes, commits and syncs, or commits signed off.
- **B20.** **Undo last commit** puts the last commit's changes back to staged and its message back in the box, if that is empty. It refuses when the commit is on a remote, when it's a merge, and when it isn't the commit the user saw.
- **B21.** **Sync** pulls, then pushes.
- **B22.** One block of changes, or the selected lines, can be staged, unstaged or, after a question, discarded. If the file changed since it was shown, nothing happens and it says so.

### Tags, remotes, new repositories

- **B23.** Tags can be made (with or without a message), pushed, and deleted here or on a remote.
- **B24.** Remotes can be added, which also fetches them, and removed. An address with a user name or password for a website in it is refused. Fetching can include every remote and forget branches that were deleted there.
- **B25.** In a directory that isn't in a repository, the review views offer to make one.

### Always

- **B26.** Documents that aren't saved yet are saved before git changes files. If one can't be saved, git isn't started.
- **B27.** Nothing is forced, amended or run without its hooks, and nothing goes online unless the user clicked something that says so.
- **B28.** An error stays in the panel until it's closed. If the panel was closed, it opens.

## Hard rules

| Rule | Here |
|---|---|
| Wrap, never rewrite | The user's own git does all of it, with their hooks, settings and login |
| No credentials, no secrets stored or logged | git's messages go through `scrub`. An address with a login in it is refused for a new remote (B24), because git would save it as text |
| Nothing typed into a session | Not affected |
| No network | Only the user's own git, on a click: fetch, pull, push, sync, publish, and deleting or pushing a branch or tag on a remote |
| Tool files: read-only, or backup + merge + dry run | Not affected |
| Git: a repository changes only on a click, nothing forced | No `--force`, `--amend`, `--no-verify`, `branch -D` or `switch --discard-changes`. A merge or rebase runs only when the user picks it |

## Decisions

- **The ⋯ menu and a list to pick from, not a fifth view.** It's how VS Code does it, and the panel is narrow. Stashes are listed under the changes, because that's what they are.
- **The branch in the status bar opens the list, not History.** That is where people look for it. History is one click away in the panel.
- **No "Force checkout"** when changes are in the way: it throws them away. **Discard** does that, by name and with a question.
- **`branch -d`, never `-D`.** It is git's own spelling of `--force`. A branch that was squash-merged on GitHub and then deleted there has to be deleted in a terminal.
- **Rebase is offered, force push isn't.** So it warns before rewriting commits that were pushed (B14).
- **"Current" and "incoming"**, as in VS Code, not "ours" and "theirs", which swap their meaning in a rebase.
- **A stash is known by its commit id.** `stash@{0}` is another one as soon as someone else stashes.
- **Pop is apply, then drop**, so the entry dropped is certainly the one applied.
- **Taking changes along uses the stash**, like VS Code. It includes new files only when one of them is in the way.
- **Blocks and lines are staged with `git apply`** on a patch cut from git's own diff. The window names lines by their position and the diff's `key`; the core reads the diff again and does nothing if the key is another one.
- **git answers in English** (`LANGUAGE=en`) for commands that change something, because "your changes are in the way" can only be told from its text.

## Where it lives

- `src/git/`: `branches.rs` (list, switch, create, rename, delete), `stash.rs`, `operation.rs` (merge, rebase, cherry-pick, revert, what is unfinished, continue, abort), `conflicts.rs`, `partial.rs` (blocks and lines), `remotes.rs` (tags and remotes). `actions.rs` gets sync, undo and the kinds of commit. `Changes` says what is unfinished.
- `src/files/mod.rs`: what rewrites or throws away lines goes through its guard.
- `desktop/src/gitops.rs`: thin commands.
- `desktop/ui/`: `gitmenu.js` (the branch button, the ⋯ menu and their questions), `prompts.js` (pick from a list, ask for text, choose between buttons), `stashes.js`.
- No new config or state keys.

## Test seams

| Seam | Covers |
|---|---|
| Files guard (`src/files/mod.rs`) | B18 and B22 leave a CLI's own directory alone |
| Git (temp repository, a remote on disk) | B2 to B8, B9 (which remote), B10, B12 to B18, B19 (all, signed off), B20 to B25, B27 |
| End to end, window: switch branches with changes in the way, stash and pop, settle a conflict, stage one block, and the rest of the menus | B1 to B3, B6, B7, B10 to B12, B14, B16 to B20, B22, B23, B25, B26, B28 |

By hand: nothing. Pushing and pulling are tested against a remote on disk, never online.

## Out of scope

- **Broken rules**: force push, amend, committing without hooks, fetching on a timer. "Undo last commit" covers most of amend.
- **Clone**: it needs a place, progress and a new workspace, which is a feature of its own.
- **Not in VS Code's menus either**: interactive rebase, bisect, submodules, reflog.
- **A three-way merge editor.** Each conflict has its buttons, and the file opens in Files to edit it by hand.
- **The CLI and the TUI.** The review panel isn't there either.

## Open questions

None.
