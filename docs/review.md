[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Reviewing changes

![The review panel next to a terminal: the changed files, a diff with a comment on one of its lines, and the Copy review button](images/review-panel.png)

The review panel shows what changed in the repository of the tab you're in, next to the terminal the AI CLI runs in. Open it with **Ctrl+Shift+G**, with the button in the title bar (its number is how many files changed), or by clicking the changes in the bottom right corner.

It follows you from tab to tab and refreshes every 3 seconds, so you see changes as the CLI makes them. Drag its left edge to resize it, or press **<>** to give it the whole width. In a window that's wide enough, the terminals keep at least 80 columns next to it.

## Look at what changed

**Changes** lists the files, and shows the one you pick line by line.

- **A dot** marks files you haven't looked at yet, and files that changed since you did. *Mark all as looked at* clears them.
- **Open file** shows the whole file in [Files](files.md), where you can edit it.
- **Uncommitted changes** is the usual view. CLIs often commit as they go, so you can also pick **Whole branch, since …** to see everything since the branch left another one.
- The CLIs' **login files** are listed, but what's in them is never shown.
- Letters say what happened: **M**odified, **A**dded, **D**eleted, **R**enamed, **U**ntracked (new), **!** conflicts, **G** a folder with a git repository of its own.

## Comment, and hand it back to the CLI

1. Click a line's number to comment on it, or drag over several. *Comment on file* is for the file as a whole. Ctrl+Enter saves, Esc cancels.
2. Press **Copy review**. All comments go on the clipboard as one text, with the file, the line numbers and the lines themselves.
3. Click into your CLI and press **Ctrl+V**.

```
Review comments on your changes:

1. src/cart.js, line 19
> +    const discount = codes[code];

Without a code this is undefined, so the total is NaN.
```

CLI Workspaces never types into a session, so pasting and pressing Enter is up to you ([why](safety.md)).

Comments follow their lines when the file changes. When the lines themselves are gone, the comment moves to the top marked *these lines changed*: often that means it's done, and you can delete it. Click the number of comments to jump to one. They're kept until you close the window.

## Commit, push, pull

- **+** stages a file, **−** unstages it, and the arrow discards its changes. The same buttons on a heading do it for all files. **Discarding can't be undone**, so it asks first. Files in a CLI's own folder (`~/.claude` and the like) aren't discarded: do that in a terminal.
- **Part of a file**: every block of changes has **Stage** and **Discard…** (or **Unstage**) at its top right. For single lines, click a line's number or drag over several: the same buttons are under the comment box.
- Write a message and press **Commit** (Ctrl+Enter). Only staged files are committed, and your hooks run as usual. The arrow next to it commits everything, commits and pushes, commits and syncs, or signs off.
- **Undo last commit** in the **⋯** menu puts its changes back to staged and its message back in the box. Not for a commit that was pushed, or a merge.
- **Push** sends your commits. The first time, it puts the branch on the remote. It never forces.
- **Pull** gets new commits and moves your branch forward. If both sides have new commits, it asks whether to merge or to rebase.
- **Sync** in the **⋯** menu pulls, then pushes. **Fetch** only asks what's new.

These run your own git with its own login, only when you click. If git needs a password, see [Troubleshooting](troubleshooting.md).

## Branches

![The list of branches to switch to, opened from the status bar](images/git-branches.png)

**Click the branch**, in the bottom right corner of the window or at the top of the panel. Type a part of a name, and press Enter to check it out: a branch, a branch on a remote (you get a local one that follows it), or a tag.

- **New branch…** starts at what is checked out, **New branch from…** at another branch or tag. Spaces become dashes.
- **Changes in the way?** If switching would overwrite changes you didn't commit, nothing happens yet. **Stash and switch** leaves them in the stash. **Take them along** puts them back on the other branch.
- **Open somewhere else?** A branch can be checked out only once. If another worktree has it, you can open that one instead.
- Rename, delete, merge and rebase are in the **⋯** menu. A branch with commits that are nowhere else isn't deleted. If you do want that, or a branch was squash-merged, the message has the command for a terminal.
- **Rebase** warns when it would change commits you already pushed: sending those takes a force push, which CLI Workspaces doesn't do.

## Stash

**⋯ › Stash** puts changes aside: those of files git knows, new files too, or only what is staged. Stashes are listed under your changes. Click one to see what's in it. Point at it for its buttons: **apply** (brings the changes back and keeps the stash), **pop** (brings them back and drops it) and **drop**.

All worktrees of a repository share one list, so you may see stashes made somewhere else.

## Merges and conflicts

When a merge, rebase, cherry-pick or revert stops at conflicts, the panel says so at the top, also when it was started in a terminal.

![A merge that stopped at conflicts: the bar with Abort and Continue, and the buttons to accept one side of a conflict](images/git-conflict.png)

1. Click a file under **Conflicts**. Over each conflict, pick **Accept current** (what was here), **Accept incoming** (what is being brought in) or **Accept both**. Or edit it with **Open file**.
2. Stage the file with **+**. To take one side for the whole file, use its **⋯** button.
3. Press **Continue**. **Skip** leaves out the commit it stopped at, and **Abort…** goes back to how it was before.

## Tags and remotes

The **⋯** menu makes, pushes and deletes tags, adds and removes remotes, and fetches from all of them. For a remote's address, leave out passwords and tokens: git would save them as plain text, so an address with one is refused.

A folder without a repository has a button to make one.

## History

**History** shows the commits as a graph, for this branch or all branches. The filled name is the branch that's checked out, and the first row stands for what isn't committed yet. Click a commit for its message, files and changes. You can comment there too.

**Right-click a commit** (or press **Actions…**) to check it out, start a branch or a tag there, cherry-pick it onto your branch, or revert it.

## Worktrees: several CLIs on one repository

Two CLIs in the same folder overwrite each other's work. A **worktree** is another folder of the same repository on its own branch, so each CLI gets its own files.

- **+ New worktree** asks for a branch and what it starts from. It goes in `<repository>-worktrees`, next to the repository, and is saved as a workspace with the look of the one you're in. Then you pick what to run there.
- Each one shows its changes and what there is to push or pull. **Open…** starts something in it.
- **Remove…** deletes the folder. The branch and its commits stay. It refuses while there are uncommitted changes, or while a tab is open in it.

A new worktree has only what's in git, so run `npm install` (or the like) there.

### Files git ignores, such as `.env`

List them once in a file called `.worktreeinclude`, at the top of the repository, and every new worktree gets its own copy:

```gitignore
# What the project needs to run
.env*
!.env.example
config/*.local.json
```

- The lines are patterns, as in `.gitignore`. Only files that match one **and** that git ignores are copied. What's in git is there already.
- **+ New worktree** shows which files it will copy, how many and how big. Untick the box to leave them out. Above 200 MB or 5,000 files it starts unticked.
- They come from the main worktree (the repository's first folder), whichever one you're in, and go to the same place. A file that's already in the new one is never replaced.
- They're copies: changing `.env` in one worktree leaves the others as they are.
- **Left out**, also when a line matches: a CLI's login file (such as `.codex/auth.json`), what a link leads to outside the repository, and repositories inside this one.
- If a file can't be copied, the worktree and the other files are still there, and a message names it.

## Keys

| Key | Does |
|---|---|
| Ctrl+Shift+G | Show / hide the panel |
| Ctrl+Shift+E | Show the [files](files.md) instead |
| ↑ / ↓ in a list | Previous / next file or commit |
| ↑ / ↓ in the changes | Previous / next line |
| C in the changes | Comment on that line |
| Ctrl+Enter | Save the comment, or commit |
| Esc | Cancel the comment |
