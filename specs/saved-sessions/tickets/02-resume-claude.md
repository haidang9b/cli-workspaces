# 02: Resume a Claude Code session from the command line

Status: done
Blocked by: 01
Covers: B9, B10, B11

## What works afterwards

`cliws resume 3f2a` opens that conversation in Claude Code, in the directory it belongs to, from wherever you are.

## Done when

- [x] B9: starts `claude --resume <full id>` in the session's directory and exits with its code; an id that matches several lists them and starts nothing
- [x] B10: directory gone, CLI not installed: says which, starts nothing
- [x] B11: changed less than a minute ago asks first; without a terminal to ask in, it refuses and says why
- [x] An id is only ever taken from the list, so nothing typed can turn into another option of the CLI
- [x] End to end (command): a stub `claude` on PATH prints its arguments and directory
- [x] Docs: `docs/history.md`, CHANGELOG, CLAUDE.md's CLI surface
- [x] `build.cmd check` passes

## Notes

- `claude --resume <id>` is ✅ in Tool facts. Its docs (code.claude.com/docs/en/sessions): it works from any directory, looks in the current project first, and says the id isn't found when two projects have a copy. If the session's own worktree is gone, it goes on in the current directory.
- `SavedSession` has the full id, the directory and `used`. `used` is the last message, not the file's date, which is what B11 needs: `Ends::modified`.
- 7 of the 171 sessions listed here belong to a directory that is gone (B10).

How it's built, for the tickets that use it:

- `launcher::resume_plan(&session, find)` checks everything and returns a `LaunchSpec` (program, args, directory), or an error that says what is missing. It starts nothing and asks nothing, so the window and the TUI can use it as it is and turn it into a `SpawnSpec`.
- `Adapter::resume_spec(&session)` returns only the arguments, `None` when the tool can't. Finding the program and the directory is the same for every tool, so it isn't in the adapter. The default is `None`: Gemini and Copilot say so until their tickets.
- `history::matching(&list, id)` finds the one that is meant: a whole id wins over ids that start with it, and two can have the same id (a copy in another directory). The window and the TUI should pass a whole id and take the list anew when one is picked, because `changed` is as old as the list.
- `SavedSession::changed` is the file's own date, and `may_be_running(now)` is B11. For ticket 03: a session that just ended here has just been written to, so Enter after it ended (B14) shouldn't ask.
- An id has to start with a letter or digit and have only those, `-` and `_`. That's checked in `resume_plan` for every tool, because an id is a file name.
- There is no option to say yes from a script: neither the spec nor this ticket has one. Without a terminal on both stdin and stderr it refuses, since the question would go unseen.
- Runs without a person aren't in the list, so `cliws resume` doesn't find them either.
- For ticket 04: the CLI gets the user's own `CLAUDE_CONFIG_DIR` as it is. If that's a relative path, it means another directory once the CLI starts in the session's; not handled.
- The real `claude` wasn't started here: everything was tried with a stub. That `--resume <id>` works is from Tool facts and its docs.
- `Home::cliws_answering` in `tests/cli_e2e.rs` runs a command in a real terminal and answers a question.
