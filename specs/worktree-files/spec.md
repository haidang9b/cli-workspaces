# Worktree files: a new worktree gets the files git leaves out

Status: shipped
Milestone: M3.3
Written: 2026-12-25

Agreed on 2026-12-25: the user took the recommended answer to every open question, without an interview.

## Problem

A new worktree has only what is in git. `.env` and local settings are missing, so the project doesn't run until you copy them by hand, every time. `docs/review.md` says as much.

## What you get

List those files once in `.worktreeinclude`, at the top of the repository. **+ New worktree** then says "copies 3 files (4 KB)" and does it.

## Behaviors

In the **window**, the only surface that makes worktrees.

- **B1.** If the repository's main worktree has a `.worktreeinclude`, the New worktree dialog names the files it will copy, how many and how big, with a box to leave them out. Without one, the dialog is as before.
- **B2.** Its lines are patterns as in `.gitignore`, with `#` comments. Only files that match one **and** that git ignores are copied; a tracked file never is.
- **B3.** They are copied from the main worktree to the same place in the new one. A file that is already there is never replaced, and a link that leads out of the repository isn't followed.
- **B4.** A CLI's login file is never copied, also when a line matches it. The dialog says it is left out.
- **B5.** If a file can't be copied, the worktree and the other files stay, and the message names it.
- **B6.** Only names, numbers and sizes are shown, and only numbers are logged. Never what is in a file.
- **B7.** Above 200 MB or 5,000 files the box starts off, with the size next to it.

## Hard rules

| Rule | Here |
|---|---|
| Wrap, never rewrite | Not affected |
| No credentials, no secrets stored or logged | A project's `.env` may hold keys. It goes from the user's own directory to the user's own directory, on a click, and into nothing of ours (B6). CLIs' logins stay out (B4) |
| Nothing typed into a session | Not affected |
| No network | None |
| Tool files: read-only, or backup + merge + dry run | Login files are refused through `files::guard`, as everywhere else |
| Git: a repository changes only on a click, nothing forced | git makes the worktree as it does now. The copies are files it ignores |

## Decisions

- **Copies, not links.** With a link, a CLI that edits `.env` in one worktree changes it in all of them.
- **`.worktreeinclude`**, the name Orca uses, instead of one of our own.
- **Copying a file that may hold keys is fine on a click**, given B4 and B6. The rule against storing secrets is about our own files.
- **The box is on by default**, up to the limit in B7: the user wrote the list, so it is what they want.
- **Which files is worked out twice**: for the dialog, and again when the user presses Create. The window only sends yes or no, never a list of paths.

## Where it lives

- `src/git/worktree.rs`: which files. git does the matching, so the patterns mean what they mean in `.gitignore`.
- `src/files/worktree.rs`: what is left out, and copying the rest. Here and not in `git`, which doesn't know the CLIs' own files: `files::guard` does.
- `desktop/src/review.rs` `add_worktree`, and `worktreeDialog` in `desktop/ui/dialogs.js`.

## Test seams

| Seam | Covers |
|---|---|
| Git: a real repository in a temp directory | B2, B3, B4, B5, B7 |
| End to end, window: make a worktree with `.env` listed, and read it in the new directory | B1, B6 |

## Out of scope

- **Running `npm install` afterwards.** A saved command in the new workspace does that (`saved-commands`).
- **Writing `.worktreeinclude` for the user**, and copying into worktrees that exist already.

## Open questions

None.
