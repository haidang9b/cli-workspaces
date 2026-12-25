# 09: Resume Copilot CLI's saved sessions

Status: todo
Blocked by: 06
Covers: B9, B10

## What works afterwards

A conversation with Copilot in the list goes on with `cliws resume`, where `copilot` is installed. Elsewhere it says that it isn't.

## Done when

- [ ] B9: resumes with `copilot --resume <id>`, in its directory
- [ ] B10: without `copilot` on PATH, says so
- [ ] What it does with one made in VS Code is known, and the list and the message fit that
- [ ] End to end (command): with and without a stub `copilot`
- [ ] Docs: `docs/history.md`, CHANGELOG; Tool facts in CLAUDE.md
- [ ] `build.cmd check` passes

## Notes

- **Waits for a computer with Copilot CLI installed.** It isn't on PATH here (2026-12-25). Check with it: that `--resume <whole id>` goes on with that session and no other, in which directory it has to start, and what it does with one made in VS Code. If it can't go on with those, `client_name` / `last_client_name` in `workspace.yaml` tell them apart.
- Then add `resume_spec` and `resumes_saved_sessions` to the adapter, and change `a_session_copilot_saved_with_a_profile_shows_it_and_resuming_starts_nothing_yet` in `tests/cli_e2e.rs`.
- Look at the same time whether two directories in `COPILOT_HOME` have two logins. If so, `config_dir_has_login` in the adapter can go, and profiles can have a `config_dir` for Copilot.
