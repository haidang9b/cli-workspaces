# 02: A command in a saved layout

Status: done
Blocked by: 01
Covers: B3, B6

## What works afterwards

A workspace opens as Claude Code on the left and `npm run dev` on the right.

## Done when

- [x] B6: `--pane run:dev` is saved and read back; a command that doesn't exist is refused
- [x] B6: removing one that a layout uses is refused and names the pane
- [x] B3: it starts when the user opens the layout, and only then
- [x] **Save as the layout of …** in the window keeps a pane that runs a command
- [x] End to end (window): open a workspace with such a layout
- [x] Docs: `docs/workspaces.md`, CHANGELOG, the `--pane` line in CLAUDE.md
- [x] `build.cmd check` passes. In `build.cmd e2e` every test passed, but never all in one run: see Notes

## Notes

For 03 (the dialog):

- `workspaces::update` works out the commands first (`remove_commands`, then `commands`), then the layout, and then checks what is left. So one save can rename a command and its pane (`test` out, `unit` in, the pane `run:unit`), or remove a command together with the pane that ran it. A rename that leaves the pane at `run:test` is refused.
- A new or changed pane needs a command that exists. A pane that stays as it was isn't checked again: a command deleted from `config.toml` by hand must not block other edits. When such a layout opens, only that pane says what's missing. Profiles do the same.
- The dialog already offers the saved commands for the panes and keeps a missing one as `(missing command dev)`: without that, saving it turned the pane into a shell. `launchChoices(overview, commands)` is worked out once, when the dialog opens, so following the list of commands at once is still to do.
- `workspaces::create` has no commands yet, so a new workspace can't have a layout with one: `save_workspace` in `desktop/src/api.rs` needs that, and both fields for `update`.

`cliws tui` and `ws open` don't read layouts, so nothing changed there.

What the full runs of `build.cmd e2e` gave, on a computer shared with other test runs. Each test that failed passed when it ran alone, and none of them is about this ticket:

- First: 49 of 50. "are those of the window that was quit last, when there were two" ended with "the window closed", a known fault of the test helper.
- Second: stopped halfway, because the helper's cleanup hung.
- Third, with a corrected helper that isn't part of this commit: 48 of 50.
  - "the tree shows the directory ..." lost a dropped file. The tree stays still for a second after the last `dragover`. A browser repeats that event all the time, the test sends it once, so a refresh that ends later replaces the row under the pointer. A copy of the test that refreshes 1.1 s after it failed in the same way.
  - "switch branches from the status bar ..." got "git is still busy (switching)": the status bar can show the new branch before `git switch` has returned, and the test goes on then. That is from reading the code, not reproduced.
