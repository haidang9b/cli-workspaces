# 01: List Claude Code's saved sessions

Status: todo
Blocked by: none
Covers: B1, B2, B4, B5, B6, B7, B8

## What works afterwards

`cliws history` lists what Claude Code saved on this computer, newest first, with a title, the directory and the age. `cliws history login --project .` narrows it down.

## Done when

- [ ] B1: the title is the CLI's own, else the first line of the first prompt, else the id
- [ ] B2: the most recently used comes first
- [ ] B4: a file with broken lines is still listed, and one that can't be read is left out without an error; the log has no text from either
- [ ] B5: only the start and the end are read, checked on a file far larger than both
- [ ] B6: a session without a prompt, a subagent's, and a run without a person aren't listed; one that can't be told apart is
- [ ] B7: the files and their times are the same before and after
- [ ] B8: `--tool`, `--project`, `--limit`, `--json`, and a query that ignores case and accents
- [ ] End to end (command): a temp home with three saved sessions; list, filter, `--json`
- [ ] Docs: new page `docs/history.md`, linked from README.md; `docs/safety.md` (session files are now read, not only looked for); CHANGELOG; CLAUDE.md's CLI surface and tree
- [ ] `build.cmd check` passes

## Notes

Seen on 2026-12-25 with Claude Code 2.1.345 (field names only):

- `ai-title` records have `aiTitle`: in the last 64 KB of 167 of 206 files, in the first 64 KB of none of the others. `last-prompt` records have `lastPrompt`.
- `user` records have `cwd`, `gitBranch`, `timestamp`, `entrypoint`, `isSidechain`. All 206 files have a `user` record in the first 64 KB.
- To check: which `entrypoint` values mean a run without a person, where a title given with `/rename` goes, and whether a `user` record can be something the user didn't type.
- A cut at 64 KB lands in the middle of a line, and maybe of a character: drop the partial line.
