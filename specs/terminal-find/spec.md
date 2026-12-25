# Terminal find: search the output, and open what it names

Status: draft
Milestone: M3.5
Written: 2026-12-25

Not grilled yet. The behaviors are a proposal, and **Open questions** lists what the user still has to decide, each with a recommended answer.

## Problem

A terminal keeps 10,000 lines, and the only way to find something in them is to scroll. When a CLI writes `src/pty/mod.rs:321`, you look the file up yourself. Links do nothing.

## What you get

A find bar in the terminal, like a browser's. Ctrl+click on a path opens that file in Files, at the line. Ctrl+click on a web address shows where it leads and offers to open or copy it.

## Behaviors

All in the **window**.

### Find

- **B1.** A key opens a find bar in the focused pane. It searches what the terminal still has, marks the matches and says which one of how many. Enter and Shift+Enter go to the next and the previous, a button minds upper and lower case, and Esc closes it and gives the keyboard back.
- **B2.** What is typed in the bar never reaches the session. The program keeps running, and new output doesn't close the bar.

### Paths

- **B3.** A path in the output that names a file in the pane's directory is underlined while the pointer is on it with Ctrl held. Ctrl+click opens it in Files, at the line and column if it has them (`a.rs:12`, `a.rs:12:5`, `a.py", line 12`, `a.ts(12,5)`).
- **B4.** A relative path counts from the directory the pane was started in. One that isn't a file there, or leads out of it, isn't a link.
- **B5.** Files that Files doesn't open, such as a CLI's login, aren't links.

### Web addresses

- **B6.** Ctrl+click on an `http` or `https` address, also one hidden behind other text (OSC 8), opens a small menu with the whole address, **Open in browser** and **Copy address**. Nothing opens before the user picks.
- **B7.** Other kinds of address (`file:`, `ms-settings:` and so on) are never links.

### Always

- **B8.** A click without Ctrl does what it does now: select, or go to the program.

## Hard rules

| Rule | Here |
|---|---|
| Wrap, never rewrite | The output is shown as it is. Links are drawn over it |
| No credentials, no secrets stored or logged | Login files aren't links (B5). Searches aren't kept |
| Nothing typed into a session | The find bar has its own field (B2). A click on a link isn't sent to the program |
| No network | CLI Workspaces still goes nowhere. The user's browser opens an address the user has seen in full and picked (B6) |
| Tool files: read-only, or backup + merge + dry run | Not affected |
| Git: a repository changes only on a click, nothing forced | Not affected |

## Where it lives

- `src/files/`: which parts of a line are paths of files in a directory, through `files::guard`. In the core, so that fast tests reach it.
- `desktop/ui/terminals.js`: the bar, and a link provider. Its `linkHandler` does nothing on purpose today: "a program's output shouldn't open anything". B6 keeps to that, because the user picks.
- `desktop/ui/vendor/xterm/`: `@xterm/addon-search` (MIT), a plain file like the other addons.
- Opening the browser: a command in `desktop/src/api.rs` that takes only `http` and `https`, without a new crate.

## Test seams

| Seam | Covers |
|---|---|
| Core functions (`files`), with a table of real compiler and CLI lines | B3, B4, B5 |
| End to end, window: print lines, find, next, Esc | B1, B2 |
| End to end, window: Ctrl+click a path; a plain click; an address and its menu, without opening the browser | B3, B6, B7, B8 |

## Out of scope

- **The TUI.** It can scroll back; the terminal around it often has its own search.
- **Following `cd`.** The window doesn't know where a shell went (B4).
- **A preview of a web page**: that would go online.

## Open questions

1. **Which key for find?** Ctrl+Shift+F is the sidebar's search now, and Windows Terminal's find. → In a terminal it finds in the output, elsewhere it stays the sidebar's. With `jump` built first, the sidebar's search is missed less.
2. **Web addresses at all?** They were left out on purpose. → Yes, through the menu in B6 only.
