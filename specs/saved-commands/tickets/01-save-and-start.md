# 01: Save a command and start it from the window

Status: todo
Blocked by: none
Covers: B1, B2, B3, B4, B5, B7, B8

## What works afterwards

`cliws ws set api --command dev="npm run dev"`, then click the workspace in the window and pick **dev**: a tab runs it.

## Done when

- [ ] B1, B7: save, show and remove; comments and order in `config.toml` stay
- [ ] B2: runs through the user's shell in the workspace's directory; quotes, `&&` and `%VAR%` arrive as they do in a terminal; Enter runs it again
- [ ] B3: nothing starts by itself
- [ ] B4: a token or `--api-key=...` is refused, and the message doesn't repeat it
- [ ] B5: `claude ...`, `claude.exe ...` and a full path to one are refused
- [ ] B8: in the workspace's menu, the + menu and an empty pane
- [ ] A config without commands is written exactly as before
- [ ] End to end (command): save, show, refuse, remove. End to end (window): start one, let it end, press Enter
- [ ] Docs: `docs/workspaces.md`, `docs/configuration.md`, CHANGELOG; the CLI surface in CLAUDE.md
- [ ] `build.cmd check` and `build.cmd e2e` pass

## Notes

- Quoting for `cmd.exe /d /c` needs care: `portable-pty` builds the command line itself.
