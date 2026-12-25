# 01: Your instructions reach Claude Code

Status: done
Blocked by: none
Covers: B1, B4, B5, B10, B12, B13, B17, B23

## What works afterwards

`cliws sync --init` makes `shared/instructions.md`. After writing something in it, `cliws sync` shows what `~/.claude/CLAUDE.md` would get, and `cliws sync --apply` writes it and says where the backup is.

## Done when

- [x] B1: `--init` makes an empty `instructions.md`, never changes one that is there, and prints the path. With no shared file, `cliws sync` says so and names `--init`
- [x] B5: a new shared part goes at the top, or a new file is made; one that is there is replaced where it is. All the rest stays byte for byte, with CRLF, LF and a byte order mark
- [x] B12: without `--apply` nothing on disk changes. Only lines of the shared part are shown: a line outside it that holds a made-up key never is
- [x] B13: the file is copied to `backups/<time>/claude/` first; if that fails, it isn't written. The last 10 runs are kept, and nothing but such backups is deleted
- [x] B17: a second `--apply` says everything is up to date, writes nothing and makes no backup
- [x] B4: a token in `instructions.md` is refused, with at most 4 characters of it, and nothing is written
- [x] B10: neither `~/.claude.json` nor a login is among the files sync may touch, for any CLI
- [x] End to end (command): init, write, preview, apply, change, apply again, with a stub for `claude`
- [x] Docs: a page `docs/config-sync.md` linked from the README, `docs/safety.md` (what is written, and that a backup is a full copy), CHANGELOG; CLAUDE.md: CLI surface, architecture, M4 with a link to the spec
- [x] `build.cmd check` passes

## Notes

- Work it out first, then write: a plan (which file, the text before and after, the lines to show) that the command prints and `--apply` carries out. The window needs the same plan in 07.
- B23: only the command calls `sync`.

For 02 (every CLI):

- A CLI takes part as soon as its adapter has an `instructions_file()`. `config_sync_never_writes_a_file_that_may_hold_a_login` lists them by name, so it has to be extended on purpose.
- `Change` knows only the text after, and whether the file is new. B14 needs the text before as well. Until then a file made between comparing and writing is overwritten without a copy.
- With an empty `instructions.md`, `cliws sync` still says "Everything is up to date", also when a shared part is there. B2 changes that.
- `apply` stops at the first file that fails. With several files it has to go on, and report each.
- Markers in `instructions.md` are refused already, but the message blames `CLAUDE.md`.
- The end-to-end tests set `CODEX_HOME` too, so no test can reach the real one.

What the review changed: the search for keys is `src/sync/secrets.rs`, stricter about shapes (`password: ...`, `https://name:password@host`, `_ghp_..._`) and looser about names (`Author:`, `TOKEN_COUNTER=`) than the one for profiles. A password of words only is found just as `NAME=value`. Files are written before anything is printed, because `cliws sync --apply | head -1` ended before writing.

Left as it is: the two markers alone on their lines in an example, such as a copy of `docs/config-sync.md`, count as the shared part. The comparison shows it before anything is written.
