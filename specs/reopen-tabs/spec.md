# Reopen tabs: get the last tabs back

Status: shipped
Milestone: M3.1 (after M3)
Written: 2026-12-25

Agreed on 2026-12-25: the user took the recommended answer to every open question, without an interview. Decided the same day: programs end when the window closes, and tabs come back only on a click.

## Problem

Closing the window ends every program in it and forgets which tabs were open. After a restart or an update you set up the same tabs, splits and names again, by hand.

## What you get

The next time the window opens, it offers **Reopen 4 tabs**. One click brings them back in the same order, with their layouts and the names you gave them. A tab closed by mistake comes back with a key.

## Behaviors

All in the **window**.

- **B1.** The window remembers its open tabs: their order, directory, workspace, layout, what each pane ran, the names the user gave, and which tab was in front.
- **B2.** On start, nothing is opened or started by itself. If tabs are remembered, the start screen lists them with **Reopen N tabs** and a button to forget them.
- **B3.** Reopening brings the tabs back in their order. Shells start. A pane that ran a CLI comes back empty, with that CLI first in its list. **Save as the layout of …** saves such a pane with that CLI, not as a shell.
- **B4.** What a program said it was doing (its title) is never saved, because it can quote a conversation.
- **B5.** A tab whose directory is gone isn't opened, and a pane whose profile is gone comes back empty. A message says which.
- **B6.** The remembered tabs are kept until the user reopens or forgets them, or closes the window with other tabs open.
- **B7.** A pane that ran a CLI also offers **Resume…**, with that directory's saved sessions, the most recent first. It never guesses which one it was.
- **B8.** **Reopen closed tab** brings back the last tab closed in this window, up to ten in a row, under the same rules.
- **B9.** If what was remembered can't be read, the window starts as if there were nothing.

## Hard rules

| Rule | Here |
|---|---|
| Wrap, never rewrite | Every program starts new, the usual way. Nothing keeps running in the background |
| No credentials, no secrets stored or logged | Directories, launches and the user's own names only (B4) |
| Nothing typed into a session | Not affected |
| No network | None |
| Tool files: read-only, or backup + merge + dry run | Not affected |
| Git: a repository changes only on a click, nothing forced | Not affected |

It also keeps "CLI Workspaces never picks or starts a layout on its own": the click is the user's (B2).

## Decisions

- **No background process that keeps programs alive**, which is how Orca does it. It would be a second program to update and debug, with CLIs running where nobody sees them.
- **A pane that ran a CLI comes back empty with a choice** (B3), and doesn't start a new conversation right away: that is rarely what you want back.
- **Resume… comes above the CLI that ran there** (B3, B7): after a restart, going on is more likely what you want than a new conversation. Its list has only that CLI's saved sessions; the switch shows every CLI's, in every directory.
- **After a CLI with a profile, the list still has every profile's**, each marked with its own (B7). The pick decides which account goes on. A profile without a config directory of its own saves in the CLI's usual place, where nothing says which profile it was, so a list of only "its" saved sessions could miss the one you want. For the same reason a pane whose profile is gone offers Resume… too.
- **Resume… isn't first where it could only say no** (B7): the CLI isn't installed, or we don't know how it resumes (Copilot CLI). Then it stays at the end, for every CLI's saved sessions.
- **The key for Reopen closed tab is Ctrl+Shift+Z**, and it's in a tab's menu (B8). Ctrl+Shift+T, the usual one, opens a new session here. In a text field or a document, where the same key is redo, it stays redo.
- **Closed tabs are only in memory** (B8), so closing the window forgets them. One whose directory is gone goes behind the other closed ones: they aren't stuck behind it, and it's tried again after them.
- **Paths in `state.json` are fine for tabs too**: workspace names and recent directories are there already.
- **`state.json` always has what the next start should offer**, so a window that is killed loses nothing: the open tabs, or with none open, the ones that are still on offer. While other tabs are open, only the window's memory has the offer (B6).
- **A tab whose directory is gone stays on offer** (B5, B6) after the others came back, until it is forgotten: the directory may be on a drive that isn't connected.
- **With two windows open at once** (nothing prevents it), there is still one list. It is the one of the window whose tabs changed last. A window that asks before it quits, because something still runs in it, saves its tabs once more then, so mostly the window that is closed last is remembered. A second window offers the tabs that are open in the first; reopening them opens them twice.

## Where it lives

- `src/state.rs`: a `tabs` list in `state.json`, next to `workspace_used`. An older cliws ignores it and drops it when it next saves; only the offer is lost.
- `src/tabs.rs`: what is remembered of a tab, and what can come back of it (B3, B5). It starts nothing.
- `desktop/src/api.rs`: save and load it. `desktop/ui/lasttabs.js`: remembering, the offer and the closed tabs. `desktop/ui/app.js`: reopening.
- `src/history/`: the filter for one CLI's saved sessions (B7).

## Test seams

| Seam | Covers |
|---|---|
| Core functions (`state`, `tabs`) | B1, B3, B4, B5, B9 |
| End to end, window: open a split tab and a renamed one, close the window, open it again, reopen | B1, B2, B3, B5, B6 |
| End to end, window: close a tab, bring it back | B8 |
| End to end, window: resume in a pane that ran a stub CLI | B7 |

## Out of scope

- **What was on the screen.** Output can hold anything, secrets too, and would have to be written to disk.
- **The TUI.**

## Open questions

None.
