# Jump: one box that goes anywhere

Status: draft
Milestone: M3.4
Written: 2026-12-25

Not grilled yet. The behaviors are a proposal, and **Open questions** lists what the user still has to decide, each with a recommended answer.

## Problem

With many tabs and workspaces, getting to one takes looking. There is a search for the sidebar and one in Files, and none for tabs.

## What you get

Press Ctrl+Shift+P, type a few letters and press Enter: you're in that tab, workspace or file.

## Behaviors

All in the **window**.

- **B1.** Ctrl+Shift+P opens the box, also from a terminal. Esc closes it and puts the keyboard back where it was. What is typed never reaches a session.
- **B2.** With nothing typed, it lists the waiting tabs, then the other tabs by last use, then workspaces and recent folders by last use.
- **B3.** Typing filters tabs (name, workspace, what the program says it's doing), workspaces (name, folder, directory) and recent folders, ignoring case and accents, and marks what matched.
- **B4.** Enter on a tab goes to it. On a workspace or recent folder it opens the menu of what to run there, as Enter in the sidebar does. Nothing starts without that second choice.
- **B5.** Typing also finds files by name in the active tab's directory. Enter opens one in Files.
- **B6.** Files come in after the rest, below it, and never move the row that is selected.
- **B7.** Files that Files doesn't open, such as a CLI's login, aren't listed.

## Hard rules

| Rule | Here |
|---|---|
| Wrap, never rewrite | Not affected |
| No credentials, no secrets stored or logged | Login files stay out (B7). What was typed isn't kept |
| Nothing typed into a session | The box has the keyboard while it is open (B1) |
| No network | None |
| Tool files: read-only, or backup + merge + dry run | Not affected |
| Git: a repository changes only on a click, nothing forced | Not affected |

## Where it lives

- `desktop/ui/`: a module of its own, on top of `pickDialog` in `prompts.js` and the sidebar's matching (`foldText`).
- Files come from `files::search::find`, which goes through `files::guard`.

## Test seams

| Seam | Covers |
|---|---|
| End to end, window: three tabs, a few workspaces; jump by typing, by Enter alone, and Esc back into the terminal | B1, B2, B3, B4 |
| End to end, window: jump to a file; a login file isn't found | B5, B6, B7 |

## Out of scope

- **Commands** such as "split this tab": the box goes to places.
- **Saved sessions.** Resume… has its own list; they could join later.
- **The TUI.**

## Open questions

1. **Ctrl+Shift+P?** → Yes: it's free, and close to VS Code's.
2. **Keep the sidebar's own search?** → Yes. It filters the tree in place, which is something else.
3. **Enter on a workspace** opens the menu, or its saved layout right away as a double-click does? → The menu, as Enter in the sidebar.
