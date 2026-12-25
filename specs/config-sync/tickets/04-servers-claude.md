# 04: MCP servers for Claude Code, as commands to run

Status: done
Blocked by: 03
Covers: B9, B10

## What works afterwards

`cliws sync` ends with the `claude mcp ...` commands that bring Claude Code's servers up to date. The user pastes them.

## Done when

- [x] B9: `add` for a new server, `remove` then `add` for a changed one, `remove` for one that is gone, all with `--scope user`. Removing one at an address says that its sign-in goes too
- [x] B9: written for PowerShell on Windows and for a POSIX shell elsewhere, and it says which. `${NAME}`, spaces and quotes in an argument reach the program as they are
- [x] B9: `--apply` remembers what was shown; the next run shows only what changed since, and `--tool claude` all of it
- [x] B10: `~/.claude.json` is never opened: a test with one that can't be read, and one that says what it looked at
- [x] Nothing starts `claude`
- [x] End to end (command): run the printed lines in a real PowerShell against a stub `claude`, and compare the arguments it got
- [x] Docs: `docs/config-sync.md`, CHANGELOG; the tool facts in CLAUDE.md
- [x] `build.cmd check` passes

## Notes

- Tried with a stand-in on Windows PowerShell 5.1: `claude mcp add-json x '{"type":"stdio"}'` arrives without its quotes, so it can't be used. `claude mcp add --scope user --env 'A=${A}' --transport stdio x -- npx -y y` arrives whole.
- A name directly after `--env` is taken for another variable, so another option has to stand between them.
- From the docs: these names are Claude Code's own: `workspace`, `claude-in-chrome`, `computer-use`, `Claude Preview`, `Claude Browser`. That `${NAME}` is filled in for servers of the scope `user` is implied there, not said.
- An argument with a double quote inside can't be passed the same way to PowerShell 5.1 and 7. If one has it, say so instead of printing a command that breaks.

For 06 and 07:

- `commands::compare` gets what starts the CLI as words, so for a profile that is `cliws run claude --profile <name> --`.
- What was shown is in `sync.json` under Claude Code's config directory. Each server has what was added last, and whether a command to take out the one before it was shown too: that is what `--tool claude` needs to show all of them again. A plan's `ours` is set only when that changes; the output then says that `--apply` remembers it.
- `ToolPlan::commands` are ready to paste, one a line, for `Shell::here()`.
- `--` is written as `'--'`: PowerShell drops a bare one when `claude` is npm's `claude.ps1`.
- Not tried with the real Claude Code: that it fills in `${NAME}` for servers of the scope `user`. Its docs imply it.
