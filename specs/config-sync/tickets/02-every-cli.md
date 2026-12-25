# 02: The same instructions in all four CLIs, and files that aren't as expected

Status: todo
Blocked by: 01
Covers: B2, B11, B14, B15, B18, B24

## What works afterwards

`cliws sync --apply` writes the instructions for each installed CLI, skips the others in one line, and leaves alone what it can't change safely.

## Done when

- [ ] Copilot CLI, Gemini CLI and Codex CLI get theirs, in the files the spec's table names. A CLI's own variable for its config directory counts
- [ ] B15: a CLI that isn't installed is skipped, in one line; `--tool` does only that one, installed or not
- [ ] B2: an empty `instructions.md` takes the shared part out; a missing one changes nothing
- [ ] B11: one marker without the other, two pairs, or text that isn't UTF-8: left alone with the reason, nothing of it quoted, the other files go on, exit code 1. Markers in `instructions.md` itself are refused
- [ ] B14: a file that changed since the comparison isn't written. A link stays a link, and what it leads to changes
- [ ] B18: `AGENTS.override.md` next to Codex CLI's file is mentioned
- [ ] B24: the log has names of CLIs and numbers only
- [ ] End to end (command): two stubs on PATH, two CLIs missing, and one file with a broken marker
- [ ] Docs: `docs/config-sync.md`, CHANGELOG; the tool facts in CLAUDE.md
- [ ] `build.cmd check` passes

## Notes

- From the docs, not tried: Copilot CLI reads `~/.copilot/copilot-instructions.md`, moved by `COPILOT_HOME`. Codex CLI reads `AGENTS.override.md` instead of `AGENTS.md` when it is there and not empty.
- Making a link needs a right on Windows that not everyone has. The test may skip itself there, but has to say so.
