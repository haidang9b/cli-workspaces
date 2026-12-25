# 01: Your instructions reach Claude Code

Status: todo
Blocked by: none
Covers: B1, B4, B5, B10, B12, B13, B17, B23

## What works afterwards

`cliws sync --init` makes `shared/instructions.md`. After writing something in it, `cliws sync` shows what `~/.claude/CLAUDE.md` would get, and `cliws sync --apply` writes it and says where the backup is.

## Done when

- [ ] B1: `--init` makes an empty `instructions.md`, never changes one that is there, and prints the path. With no shared file, `cliws sync` says so and names `--init`
- [ ] B5: a new shared part goes at the top, or a new file is made; one that is there is replaced where it is. All the rest stays byte for byte, with CRLF, LF and a byte order mark
- [ ] B12: without `--apply` nothing on disk changes. Only lines of the shared part are shown: a line outside it that holds a made-up key never is
- [ ] B13: the file is copied to `backups/<time>/claude/` first; if that fails, it isn't written. The last 10 runs are kept, and nothing but such backups is deleted
- [ ] B17: a second `--apply` says everything is up to date, writes nothing and makes no backup
- [ ] B4: a token in `instructions.md` is refused, with at most 4 characters of it, and nothing is written
- [ ] B10: neither `~/.claude.json` nor a login is among the files sync may touch, for any CLI
- [ ] End to end (command): init, write, preview, apply, change, apply again, with a stub for `claude`
- [ ] Docs: a page `docs/config-sync.md` linked from the README, `docs/safety.md` (what is written, and that a backup is a full copy), CHANGELOG; CLAUDE.md: CLI surface, architecture, M4 with a link to the spec
- [ ] `build.cmd check` passes

## Notes

- Work it out first, then write: a plan (which file, the text before and after, the lines to show) that the command prints and `--apply` carries out. The window needs the same plan in 07.
- B23: only the command calls `sync`.
