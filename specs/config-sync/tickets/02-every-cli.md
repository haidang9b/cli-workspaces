# 02: The same instructions in all four CLIs, and files that aren't as expected

Status: done
Blocked by: 01
Covers: B2, B11, B14, B15, B18, B24

## What works afterwards

`cliws sync --apply` writes the instructions for each installed CLI, skips the others in one line, and leaves alone what it can't change safely.

## Done when

- [x] Copilot CLI, Gemini CLI and Codex CLI get theirs, in the files the spec's table names. A CLI's own variable for its config directory counts
- [x] B15: a CLI that isn't installed is skipped, in one line; `--tool` does only that one, installed or not
- [x] B2: an empty `instructions.md` takes the shared part out; a missing one changes nothing
- [x] B11: one marker without the other, two pairs, or text that isn't UTF-8: left alone with the reason, nothing of it quoted, the other files go on, exit code 1. Markers in `instructions.md` itself are refused
- [x] B14: a file that changed since the comparison isn't written. A link stays a link, and what it leads to changes
- [x] B18: `AGENTS.override.md` next to Codex CLI's file is mentioned
- [x] B24: the log has names of CLIs and numbers only
- [x] End to end (command): two stubs on PATH, two CLIs missing, and one file with a broken marker
- [x] Docs: `docs/config-sync.md`, CHANGELOG; the tool facts in CLAUDE.md
- [x] `build.cmd check` passes

## Notes

- From the docs, not tried: Copilot CLI reads `~/.copilot/copilot-instructions.md`, moved by `COPILOT_HOME`. Codex CLI reads `AGENTS.override.md` instead of `AGENTS.md` when it is there and not empty.
- Making a link needs a right on Windows that not everyone has. The test may skip itself there, but has to say so.

For 03 (MCP servers):

- A plan has one `ToolPlan` per CLI, with its `changes`, `notes` (shown in a line each) and `left` (files that aren't as wanted, with the reason in `Why`, exit code 1). A settings file is one more `Change`.
- `plan` returns `None` when there is no shared file at all. With two of them, either may be missing on its own (B2).
- `Change.lines` is what is shown. For a server these are the lines of its own entry, nothing around it.
- `apply` compares the file with what the plan read, so `sync.json` has to be written after the file, and only for files that were.
- The end-to-end tests that care which CLIs are installed use `cliws_finding` with only the stubs on PATH.

Making a symlink needs a right that isn't there on this computer; the tests say so when they run. For the link that has to stay one a hard link is used instead, which breaks just the same when a file is replaced instead of written. That a link to the shared file itself is refused was not seen here, only on CI.
