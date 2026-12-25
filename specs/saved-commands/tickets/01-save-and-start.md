# 01: Save a command and start it from the window

Status: done
Blocked by: none
Covers: B1, B2, B3, B4, B5, B7, B8

## What works afterwards

`cliws ws set api --command dev="npm run dev"`, then click the workspace in the window and pick **dev**: a tab runs it.

## Done when

- [x] B1, B7: save, show and remove; comments and order in `config.toml` stay
- [x] B2: runs through the user's shell in the workspace's directory; quotes, `&&` and `%VAR%` arrive as they do in a terminal; Enter runs it again
- [x] B3: nothing starts by itself
- [x] B4: a token or `--api-key=...` is refused, and the message doesn't repeat it
- [x] B5: `claude ...`, `claude.exe ...` and a full path to one are refused
- [x] B8: in the workspace's menu, the + menu and an empty pane
- [x] A config without commands is written exactly as before
- [x] End to end (command): save, show, refuse, remove. End to end (window): start one, let it end, press Enter
- [x] Docs: `docs/workspaces.md`, `docs/configuration.md`, CHANGELOG; the CLI surface in CLAUDE.md
- [x] `build.cmd check` and `build.cmd e2e` pass

## Notes

For all three:

- A command is `Launch::Command { name }`: `run:dev` as text, `{ kind: 'command', name: 'dev' }` in JSON. It holds the name only. `launcher::session_spec` looks the line up with `Config::command` each time it starts, so running it again after a change runs the new line, and it needs the workspace's name. A tab has to follow a workspace that gets another name, or Enter finds nothing (the window: `renameTabTargets`).
- The rules (no secrets, no CLI, one line) are in `validate_command`, called by `Workspace::validate`, so they hold for the dialog and for a config edited by hand.
- `workspaces::update` takes `remove_commands` and `commands`, in that order. Removing `test` and saving its line as `unit` in one call renames it.

For 02 (layouts):

- `"run:dev"` already parses as a pane. `Workspace::validate` refuses it with "a layout can't run a saved command yet", so **Save as the layout of …** says so too. Replace that, and the test `a_layout_does_not_take_a_saved_command_yet`.
- `normalizeLaunch`, `launchKey` and `paneSelect` in `dialogs.js` know only shells and CLIs: saving the dialog would turn such a pane into a shell. That has to change in 02, not in 03.

For 04 (TUI):

- `App::spawn` already starts one; only the menu is missing. On Windows, cmd's title is just its own path. The window ignores that for a command and shows its name (`paneProgramTitle`); the TUI needs the same.

How a line gets to cmd: portable-pty turns quotes in an argument into `\"`, which cmd doesn't understand, and has no way to pass a command line as it is. `src/pty/shell.rs` puts the line in the variable `CLIWS_COMMAND` and has one cmd start another with it, so the program sees that variable too. PowerShell gets it with `-Command`, others with `-c`. Git Bash takes two backslashes in an argument for one; that isn't handled.

`ws add` has no `--command`: the spec has it only on `ws set`.
