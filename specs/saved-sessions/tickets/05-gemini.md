# 05: Gemini CLI's saved sessions

Status: todo
Blocked by: 02
Covers: B1, B9, B10

## What works afterwards

Gemini's conversations are in the same list, and resume in their directory.

## Done when

- [ ] B1: listed with title or first prompt, directory and age
- [ ] B9: resumes the one that was picked, also when a newer one was saved in between
- [ ] B10: one that can't be matched to Gemini's own list says so and starts nothing
- [ ] End to end (command): a stub `gemini` on PATH
- [ ] Docs: `docs/history.md`, CHANGELOG; Tool facts in CLAUDE.md
- [ ] `build.cmd check` passes

## Notes

- Seen on 2026-12-25: `~/.gemini/tmp/<slug>/chats/session-<time><id>.jsonl`, one file on this machine. What is in it is still ❓. `.project_root` next to `chats/` and `~/.gemini/projects.json` lead to the directory.
- Tool facts says it resumes by index within the project, not by id, checked on 0.32.1. The installed one has updated itself since: check `gemini --help` again, an id may work now.
