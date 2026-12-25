# 03: Edit commands in the window

Status: done
Blocked by: 02
Covers: B9

## What works afterwards

The workspace dialog has a list of commands to add, change and remove, and offers them for each pane of the layout.

## Done when

- [x] B9: add, change, rename and remove; the choices for the panes follow at once
- [x] A refused text (B4, B5) says why next to its field, and the dialog stays open
- [x] End to end (window): add a command, use it in a layout, save, open the workspace
- [x] Docs: `docs/desktop-window.md`, CHANGELOG; screenshot of the dialog
- [x] `build.cmd check` passes, and so do the window tests of this ticket and `workspaces.test.mjs`. The full `build.cmd e2e` comes with the merge

## Notes

For 04 (TUI):

- `config::check_commands` says what is wrong with each name and each line, without the workspace's name in front, for a form that shows it next to the field. The rules are the same functions that saving uses.

How it works now:

- `workspaces::create` takes `commands` too, so a new workspace can have a layout that runs them. `cliws ws add` still has no `--command`: the spec has it only on `ws set`.
- The dialog sends what changed (`commands`, `removeCommands`), not the whole list, so a command saved with `cliws` meanwhile isn't lost. A pane belongs to a row of the list, not to a name: renaming carries it along in the same save.
- Removing a command that a pane on show runs is refused in the dialog, which names the pane. The core's own message talks about `--pane`, and says it only when saving.
- What is wrong with a field is said once it's left, and only after the mouse button is up. Before that, the message moved the button that was being pressed, and the click was lost (`released` in `commands.js`).

Fixed on the way: saving a command with a token in its name, and a pane that runs it, repeated the whole name in the message. The commands are checked before the panes now. Still there: `cliws ws set --pane "run:<text>"` repeats what was typed when no command can have that name.
