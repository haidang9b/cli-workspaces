# 06: Copilot CLI's saved sessions

Status: todo
Blocked by: 02
Covers: B1, B7, B9, B10

## What works afterwards

Copilot's conversations are in the same list. They resume where `copilot` is installed; elsewhere the list says it isn't.

## Done when

- [ ] B1: listed with title or first prompt, directory and age
- [ ] B7: `session-store.db` is never opened
- [ ] B9: resumes with `copilot --resume <id>`
- [ ] B10: without `copilot` on PATH it is listed, and resuming says what is missing
- [ ] End to end (command): with and without a stub `copilot`
- [ ] Docs: `docs/history.md`, CHANGELOG; Tool facts in CLAUDE.md
- [ ] `build.cmd check` passes

## Notes

- Seen on 2026-12-25: 16 directories in `~/.copilot/session-state/`. The newest `workspace.yaml` has the keys `id`, `cwd`, `client_name`, `last_client_name`, `user_named`, `summary_count`, `fork_count`, `created_at`, `updated_at`, and no title; look in `events.jsonl`.
- `copilot` isn't on PATH here, and `copilot --resume <id>` is ❓. Without a way to check it, build the list and leave resuming out.
- Sessions made by VS Code may be in the same place (`client_name`). Can the CLI resume those?
