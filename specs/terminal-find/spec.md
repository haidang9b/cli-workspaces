# Terminal find: search the output, and open what it names

Status: shipped
Milestone: M3.5
Written: 2026-12-25

Agreed on 2026-12-25: the user took the recommended answer to every open question, without an interview.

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

## Decisions

- **Ctrl+Shift+F finds in the output when a terminal has the keyboard**, and stays the sidebar's search elsewhere (B1). It is Windows Terminal's key for find. With `jump` built first, the sidebar's search is missed less.
- **Web addresses open only through the menu in B6.** They were left out on purpose before; seeing the whole address and picking keeps to that.

Made while building ticket 02, and not asked about:

- **A line is looked up only while Ctrl is held** and the pointer rests on it, not on every move. So output can't make the window look at the disk by itself, and a flood of it asks nothing.
- **A path that leads elsewhere is refused by its text**, before the disk is looked at: on Windows a look at `\\server\share` already sends something to that server. The same goes for drives, devices such as `nul`, and names Windows would change.
- **A full path in the directory counts** (B3), also written with another case, or without quotes when the directory has a space in its name. That is how compilers and stack traces print it.
- **After Ctrl+click the keyboard stays in the terminal**, as after a click in the tree. Files saves by itself, so the next words of a prompt must not land in the file.

Made while building ticket 01, and not asked about:

- **The match the bar is at isn't selected**, only marked. With a selection Ctrl+C copies, so it wouldn't stop the program after a find, and new output would take away what the user selected.
- **Typing goes to the nearest match**: the last one on the screen, or before it. In a terminal the newest lines matter most. From there Enter goes down and Shift+Enter up, as in a browser.
- **At most 1,000 matches are marked and counted** (`1000+`), the oldest ones, and always the one the bar is at. Each mark costs time with every new line.
- **The bar lies over the output**, at the top right, or at the bottom when the match would be under it. A row of its own would resize the terminal, and programs draw anew then.

Made while building ticket 03, and not asked about:

- **The menu shows an address in plain ASCII, exactly as it opens** (B6): `Hà_Nội` in a path is `H%C3%A0_N%E1%BB%99i`. That reads worse, but nothing in it can be invisible, turn the rest around or look like another letter. The site is in bold, and under it stands what could mislead: a user name in front of the site, and how a name in punycode reads. **Copy address** copies the same text.
- **The backend decides what an address is, and opens only what it would show itself.** The page passes on what the program wrote, and gets back what may be shown. Sent something else to open, the backend refuses it.
- **An address of more than 2,048 characters can be read and copied, but not opened**: Windows takes no more, and part of an address would be another one.
- **`www.example.com` without `http://` isn't a link.** Neither is anything that a URL parser refuses, such as `https://$HOST/`.
- **Links a program makes itself keep the underline xterm.js gives them without Ctrl.** They still open nothing without it (B8).

## Where it lives

- `src/files/output.rs`: which parts of a line are paths of files in a directory, through `files::guard`. In the core, so that fast tests reach it.
- `desktop/ui/outputlinks.js`: the link provider for xterm.js, and what Ctrl does, also for the links of OSC 8 (`linkHandler`). `desktop/ui/findbar.js`: the bar.
- `src/web.rs`: where a line has web addresses, what is shown of one, and handing one to the browser. In the core for the same reason. `desktop/src/web.rs`: its commands, with the URL parser that Tauri brings along, so without a new crate. `desktop/ui/webaddress.js`: the menu.
- `desktop/ui/vendor/xterm/`: `@xterm/addon-search` (MIT), a plain file like the other addons.

## Test seams

| Seam | Covers |
|---|---|
| Core functions (`files`), with a table of real compiler and CLI lines | B3, B4, B5 |
| Core functions (`web`): addresses in a line, what is refused, what would be opened. Nothing opens | B6, B7 |
| End to end, window: print lines, find, next, Esc | B1, B2 |
| End to end, window: Ctrl+click a path; a plain click; an address and its menu, without opening the browser | B3, B6, B7, B8 |

## Out of scope

- **The TUI.** It can scroll back; the terminal around it often has its own search.
- **Following `cd`.** The window doesn't know where a shell went (B4).
- **A preview of a web page**: that would go online.

## Open questions

None.
