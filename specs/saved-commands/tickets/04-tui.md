# 04: Start a command in the TUI

Status: done
Blocked by: 01
Covers: B10

## What works afterwards

In `cliws tui`, a workspace's menu lists its commands, and picking one opens a tab.

## Done when

- [x] B10: listed after the CLIs; Enter starts one; the tab carries its name
- [x] End to end (TUI): start one that prints a line
- [x] Docs: `docs/tui.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

How it's built:

- `App::open_menu` adds a workspace's commands after the profiles, with their lines as the dim text. `App::spawn` already started them. The TUI has no quoting of its own.
- The tab is `shop: dev`, by the window's rule (`Tab::program`, `paneProgramTitle` in `app.js`): a title that is only the path of a program doesn't count, any other title of the program does. So a tab whose program sets a title of its own shows that instead of `dev`, as in the window. A name the user gave wins over both.
- `r` runs one again after it ended, as for every tab here; Enter closes the tab. B2 says Enter, which is the window's key. The line is looked up again, so a changed one runs as it is now, and one that was removed says so.
- With ten commands and the four CLIs the menu fits 24 rows, with room for three profiles (snapshot `a_menu_with_ten_commands_fits_24_rows`). A longer one already scrolled, but nothing showed that there was more: it says `↓ 5 more` now. That goes for the Where menu too.
- A long line is cut at its end, where a path is cut at its start (`MenuItem::detail_from_start`).

The log had a command's line in three cases, shown by the end-to-end test:

- `config.toml` couldn't be read after a change by hand: the message quotes the line with the mistake. It's shown, and the log only says that the file can't be read.
- A command couldn't be started with PowerShell on Windows: portable-pty quotes the whole command line in its error. `PtyError::Spawn` leaves that out now, also for the window.
- portable-pty logs the same error by itself, and env vars at `trace`. `logging.rs` turns its log off.

Nothing under `desktop/` changed, so no window test was run. The spec's status stays as it is until ticket 03 is merged too.
