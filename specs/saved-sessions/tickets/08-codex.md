# 08: Codex CLI's saved sessions

Status: todo
Blocked by: 02
Covers: B1, B9, B10

## What works afterwards

Codex's conversations are in the same list, and resume in their directory.

## Done when

- [ ] B1: listed with title or first prompt, directory and age
- [ ] B9: resumes with `codex resume <id>`
- [ ] B10: without `codex` on PATH, says so
- [ ] End to end (command): a stub `codex` on PATH
- [ ] Docs: `docs/history.md`, CHANGELOG; Tool facts in CLAUDE.md
- [ ] `build.cmd check` passes

## Notes

- **Waits for a computer with Codex installed.** Every fact about it is ❓, and it isn't on PATH here (2026-12-25), although `~/.codex` exists.
- `~/.codex/auth.json` is its login: never opened.
