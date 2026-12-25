# 02: Open a file the output names

Status: done
Blocked by: none
Covers: B3, B4, B5, B8

## What works afterwards

Ctrl+click on `src/pty/mod.rs:321` in a terminal opens Files at that line.

## Done when

- [x] B3: the four ways to write a line number, paths with `\` and `/`, with spaces in quotes, and one that wraps over two rows
- [x] B4: only files that exist in the pane's directory; nothing outside it
- [x] B5: a login file isn't a link
- [x] B8: without Ctrl, selecting and programs that use the mouse work as before
- [x] Moving the pointer over a busy terminal doesn't slow it down: only the row under the pointer is looked at
- [x] End to end (window): print a path, Ctrl+click it, Files shows the line
- [x] Docs: `docs/desktop-window.md`, `docs/files.md`, CHANGELOG
- [x] `build.cmd check` and `build.cmd e2e` pass (see Notes)

## Notes

- xterm.js has `registerLinkProvider` built in; no addon is needed.
- **What is a path** is decided by `files::output_links` (`src/files/output.rs`). By the text first (`Directory::inside`), then by the disk, through `files::readable_file`. The page sends one line and gets places in it back, in UTF-16 units.
- **The pane's directory is the tab's**: `startPane` in `app.js` is the only place that makes a `TerminalSession`, always in `tab.target.dir`, and that never changes. Files shows the active tab's directory, but may be a moment behind, so `review.openFile` sets it first. If panes ever get a directory of their own, Files has to follow the pane.
- **xterm.js asks a provider too seldom**: only when the pointer comes to another row, not when Ctrl goes down, an answer arrives, the output changes, or the pointer returns to the same character. `OutputLinks._askAgain` makes it look again, with two mouse events that don't bubble, so the program doesn't hear them.
- **Not links**: a path that a program breaks over lines itself, as a CLI with a layout of its own does (only rows that the terminal wrapped are joined); the `a/` and `b/` paths of a git diff. A range such as `(12,5,12,9)` opens the file without a line.
- **Window tests after the merge**: 54 of 55, with a correction of the test helper that is a commit of its own. The other one, staging one block in the review panel, is an older fault there: a diff that was asked for twice was drawn twice.

For ticket 03 (web addresses):

- `OutputLinks` in `desktop/ui/outputlinks.js` takes `find(text)` and `open(link, event)`. `find` may return addresses too: anything with `start` and `end`, plus fields of your own that come back in `open`. `event` is the mouse event, for the place of the menu. Holding Ctrl, the underline, and keeping the press from the program then work without a change.
- `files::output_links` skips a word with `://` in it, so an address never gives a path as well.
- An address behind other text (OSC 8) doesn't come through `OutputLinks`. xterm.js finds it itself, underlines it without Ctrl, and calls `linkHandler.activate(event, address)` in `terminals.js`, which does nothing today. Check `ctrlHeld(event)` (exported by `outputlinks.js`) and `event.button === 0` there. The press still goes to a program that uses the mouse: `hover` and `leave` of `linkHandler` can say when the pointer is on one, as `_over` does in `OutputLinks`.
- Window tests: `holdingCtrl`, `pointAt` and `clickOutput` in `desktop/e2e/window.mjs`; `link` and `noLink` in `desktop/e2e/output.test.mjs`.
