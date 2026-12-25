# Reopen tabs: get the last tabs back

Status: draft
Milestone: M3.1 (after M3)
Written: 2026-12-25

Not grilled yet. The behaviors are a proposal, and **Open questions** lists what the user still has to decide, each with a recommended answer. Decided on 2026-12-25: programs end when the window closes, and tabs come back only on a click.

## Problem

Closing the window ends every program in it and forgets which tabs were open. After a restart or an update you set up the same tabs, splits and names again, by hand.

## What you get

The next time the window opens, it offers **Reopen 4 tabs**. One click brings them back in the same order, with their layouts and the names you gave them. A tab closed by mistake comes back with a key.

## Behaviors

All in the **window**.

- **B1.** The window remembers its open tabs: their order, directory, workspace, layout, what each pane ran, the names the user gave, and which tab was in front.
- **B2.** On start, nothing is opened or started by itself. If tabs are remembered, the start screen lists them with **Reopen N tabs** and a button to forget them.
- **B3.** Reopening brings the tabs back in their order. Shells start. A pane that ran a CLI comes back empty, with that CLI first in its list.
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

## Where it lives

- `src/state.rs`: a `tabs` list in `state.json`, next to `workspace_used`. An older cliws ignores it and drops it when it next saves; only the offer is lost.
- `desktop/src/api.rs`: save and load it. `desktop/ui/app.js`: the offer and reopening.

## Test seams

| Seam | Covers |
|---|---|
| Core functions (`state`) | B1, B4, B9 |
| End to end, window: open a split tab and a renamed one, close the window, open it again, reopen | B1, B2, B3, B5, B6 |
| End to end, window: close a tab, bring it back | B8 |
| End to end, window: resume in a pane that ran a stub CLI | B7 |

## Out of scope

- **What was on the screen.** Output can hold anything, secrets too, and would have to be written to disk.
- **The TUI.**

## Open questions

1. **Panes that ran a CLI** come back empty with a choice, instead of starting a new conversation right away? → Yes: a new conversation is rarely what you want back.
2. **The key for Reopen closed tab.** Ctrl+Shift+T, the usual one, opens a new session here. → Ctrl+Shift+Z, and in a tab's menu.
3. **Paths in `state.json`.** Workspace names and recent directories are there already. Fine for tabs too? → Yes.
