# 02: Resume a Claude Code session from the command line

Status: todo
Blocked by: 01
Covers: B9, B10, B11

## What works afterwards

`cliws resume 3f2a` opens that conversation in Claude Code, in the directory it belongs to, from wherever you are.

## Done when

- [ ] B9: starts `claude --resume <full id>` in the session's directory and exits with its code; an id that matches several lists them and starts nothing
- [ ] B10: directory gone, CLI not installed: says which, starts nothing
- [ ] B11: changed less than a minute ago asks first; without a terminal to ask in, it refuses and says why
- [ ] An id is only ever taken from the list, so nothing typed can turn into another option of the CLI
- [ ] End to end (command): a stub `claude` on PATH prints its arguments and directory
- [ ] Docs: `docs/history.md`, CHANGELOG, CLAUDE.md's CLI surface
- [ ] `build.cmd check` passes

## Notes

- `claude --resume <id>` is ✅ in Tool facts. To check: whether it finds a session from another directory, or only from its own.
