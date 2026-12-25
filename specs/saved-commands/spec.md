# Saved commands: a pane that runs `npm run dev`

Status: draft
Milestone: M3.6
Written: 2026-12-25

Not grilled yet. The behaviors are a proposal, and **Open questions** lists what the user still has to decide, each with a recommended answer.

## Problem

A pane can run a shell or a CLI. The dev server and the test watcher next to them are typed again every time, also in a workspace with a saved layout.

## What you get

Save `npm run dev` in a workspace as `dev`. It is then in the workspace's menu next to the CLIs, and a layout can have a pane that runs it.

## Behaviors

### Everywhere

- **B1.** A workspace can save commands, each with a name. Written as a launch, one is `run:dev`.
- **B2.** A command runs as the pane's own program, through the user's shell, in the workspace's directory. It is never typed into a session. When it ends, the pane says so, and Enter runs it again.
- **B3.** A command starts only when the user picks it or opens a layout it is part of.
- **B4.** A text with a token in it, or an option such as `--api-key`, is refused as in profiles, and the message shows at most 4 characters of it.
- **B5.** A command that starts one of the CLIs is refused, and the message points to profiles. A saved `claude -p "go on"` would be an automatic prompt.
- **B6.** A pane of a layout can run a command of its workspace. Removing a command that a layout uses is refused, and the message says which pane.

### `cliws` command

- **B7.** `cliws ws set <n> --command dev="npm run dev"` saves one, `--no-command dev` removes it, and `ws show` lists them. `--pane run:dev` puts one in a layout.

### Window

- **B8.** Commands are in the workspace's menu, the **+** menu and an empty pane's list.
- **B9.** The workspace dialog adds, changes and removes them, and offers them for the panes of a layout.

### TUI

- **B10.** Commands are in the workspace's menu.

## Hard rules

| Rule | Here |
|---|---|
| Wrap, never rewrite | Not affected: CLIs keep starting through their adapter (B5) |
| No credentials, no secrets stored or logged | The same checks as profiles (B4). The log has a command's name, not its text |
| Nothing typed into a session | The command is the program that is started (B2) |
| No network | None of ours. What a command does is the user's business, as in any terminal |
| Tool files: read-only, or backup + merge + dry run | Not affected |
| Git: a repository changes only on a click, nothing forced | Not affected |

## Where it lives

- `src/config.rs`: `[workspaces.<name>.commands]` with `dev = "npm run dev"`. **An older cliws refuses the whole file** once a command is saved (`deny_unknown_fields`); it stays readable until then.
- `src/launcher.rs`: a third kind of `Launch`, with its label, and its part of `session_spec`.
- `src/workspaces.rs`: save, remove, check. The window and the TUI call the same functions.

## Test seams

| Seam | Covers |
|---|---|
| Core functions (`config`, `workspaces`) | B1, B4, B5, B6 |
| Launch plan | B2 |
| End to end, commands: save, show, refuse, remove | B4, B5, B6, B7 |
| End to end, window: start one from the menu, let it end, Enter; open a layout with one | B2, B3, B8, B9 |
| End to end, TUI: start one | B10 |

## Out of scope

- **Commands for every workspace**, and finding them in `package.json`.
- **Running one after making a worktree, or on a timer.**
- **Prompts.** Orca's version saves those too; here that would be automating a conversation.

## Open questions

1. **Per workspace, not for all of them?** → Yes: `npm run dev` means something in one project.
2. **A new key in `config.toml`** that an older cliws can't read, once it's used? → Yes. Layouts did the same.
3. **Refusing CLIs in commands** (B5)? It checks the first word only, so it's a signpost, not a lock. → Yes.
4. **Which shell?** → The one a shell pane starts.
