# 01: List Claude Code's saved sessions

Status: done
Blocked by: none
Covers: B1, B2, B4, B5, B6, B7, B8

## What works afterwards

`cliws history` lists what Claude Code saved on this computer, newest first, with a title, the directory and the age. `cliws history login --project .` narrows it down.

## Done when

- [x] B1: the title is the CLI's own, else the first line of the first prompt, else the id
- [x] B2: the most recently used comes first
- [x] B4: a file with broken lines is still listed, and one that can't be read is left out without an error; the log has no text from either
- [x] B5: only the start and the end are read, checked on a file far larger than both
- [x] B6: a session without a prompt, a subagent's, and a run without a person aren't listed; one that can't be told apart is
- [x] B7: the files and their times are the same before and after
- [x] B8: `--tool`, `--project`, `--limit`, `--json`, and a query that ignores case and accents
- [x] End to end (command): a temp home with three saved sessions; list, filter, `--json`
- [x] Docs: new page `docs/history.md`, linked from README.md; `docs/safety.md` (session files are now read, not only looked for); CHANGELOG; CLAUDE.md's CLI surface and tree
- [x] `build.cmd check` passes

## Notes

Seen on 2026-12-25 with Claude Code 2.1.345 (field names only):

- `ai-title` records have `aiTitle`: in the last 64 KB of 167 of 206 files, in the first 64 KB of none of the others. `last-prompt` records have `lastPrompt`.
- `user` records have `cwd`, `gitBranch`, `timestamp`, `entrypoint`, `isSidechain`. All 206 files have a `user` record in the first 64 KB.
- `entrypoint`: `cli`, `claude-vscode` (a person in VS Code), `sdk-cli` (`claude -p`). Its docs say its own picker hides those last ones too. A session is hidden only when all it says is `sdk...`.
- A title given with `/rename`: no file here has one. The program has a `custom-title` record with `customTitle`, so that comes first, but it's **not checked on a real file**. `agent-name` is the default display name, not a title.
- `user` records the user didn't type: `isMeta`, and texts that start with `<command-name>` (built-in commands), `<local-command-...>` or `<ide_...>`. Skills start with `<command-message>` and read as `/build docs/a.md`.
- The directory: the one of those mentioned that the folder is named after, else the first. Of 206 files, 93 differed only in the drive letter's case or had moved.
- The file's date is later than the last message in 122 of 206 files (it's written again on exit), so "last used" is the last record with a `timestamp`, else the file's date.
- B5, release build: 0.08 s for 1,000 made-up files of 223 KB, 0.05 s for the 206 real ones (5.3 MB on average, 1.1 GB together). The first time they are ever opened it's 2.4 s (virus scanner, about 20 ms a file), which is over the second in B5. Reading one after the other it was about 8 times that, hence `read_all`.
- A line that isn't understood is counted, and the log names the file and how many, at `debug` as CLAUDE.md asks. Never log serde's message: it quotes the text. A file whose only prompt is in such a line is listed. In the 206 real files there is none.
- `<bash-...>` records (`!` commands) aren't prompts. The tags are in the program; no file here has one.
- A first prompt that goes past the first 64 KB isn't seen (B5).
- `--project` includes the directories inside it, and compares without asking the disk about each saved directory: it may be on a server that's gone. No test covers that part.
- Several words in the query all have to match, in any order. In `--json` the list is `saved_sessions`.
- `cliws doctor` still shows `~/.claude/projects` when `CLAUDE_CONFIG_DIR` is set. Older than this ticket. `--tool gemini` and the others say they can't be listed yet.
- The home directory can't be moved on Windows, so `tests/cli_e2e.rs` sets `CLAUDE_CONFIG_DIR` for every command. The next CLIs need such a way too.
- A cut at 64 KB lands in the middle of a line, and maybe of a character: drop the partial line.
