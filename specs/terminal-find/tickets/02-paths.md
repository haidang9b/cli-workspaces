# 02: Open a file the output names

Status: todo
Blocked by: none
Covers: B3, B4, B5, B8

## What works afterwards

Ctrl+click on `src/pty/mod.rs:321` in a terminal opens Files at that line.

## Done when

- [ ] B3: the four ways to write a line number, paths with `\` and `/`, with spaces in quotes, and one that wraps over two rows
- [ ] B4: only files that exist in the pane's directory; nothing outside it
- [ ] B5: a login file isn't a link
- [ ] B8: without Ctrl, selecting and programs that use the mouse work as before
- [ ] Moving the pointer over a busy terminal doesn't slow it down: only the row under the pointer is looked at
- [ ] End to end (window): print a path, Ctrl+click it, Files shows the line
- [ ] Docs: `docs/desktop-window.md`, `docs/files.md`, CHANGELOG
- [ ] `build.cmd check` and `build.cmd e2e` pass

## Notes

- xterm.js has `registerLinkProvider` built in; no addon is needed.
