[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Reviewing changes

![The review panel next to a terminal: the changed files, a diff with a comment on one of its lines, and the Copy review button](images/review-panel.png)

The review panel shows what changed in the repository of the tab you're in, next to the terminal the AI CLI runs in. Open it with **Ctrl+Shift+G**, with the button in the title bar (its number is how many files changed), or by clicking the branch or the changes in the bottom right corner.

It follows you from tab to tab and refreshes every 3 seconds, so you see changes as the CLI makes them. Drag its left edge to resize it, or press **<>** to give it the whole width.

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
- Write a message and press **Commit** (Ctrl+Enter). Only staged files are committed, and your hooks run as usual.
- **Push** sends your commits. The first time, it puts the branch on the remote. It never forces.
- **Pull** gets new commits and moves your branch forward. If both sides have new commits it says so and changes nothing: merge or rebase in a terminal.
- **Fetch** only asks what's new.

These run your own git with its own login, only when you click. If git needs a password, see [Troubleshooting](troubleshooting.md).

## History

**History** shows the commits as a graph, for this branch or all branches. The filled name is the branch that's checked out, and the first row stands for what isn't committed yet. Click a commit for its message, files and changes. You can comment there too.

## Worktrees: several CLIs on one repository

Two CLIs in the same folder overwrite each other's work. A **worktree** is another folder of the same repository on its own branch, so each CLI gets its own files.

- **+ New worktree** asks for a branch and what it starts from. It goes in `<repository>-worktrees`, next to the repository, and is saved as a workspace with the look of the one you're in. Then you pick what to run there.
- Each one shows its changes and what there is to push or pull. **Open…** starts something in it.
- **Remove…** deletes the folder. The branch and its commits stay. It refuses while there are uncommitted changes, or while a tab is open in it.

A new worktree has only what's in git: run `npm install` (or the like) and copy files such as `.env` yourself.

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
