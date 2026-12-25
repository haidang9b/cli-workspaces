# 03: Go on with the conversation in a reopened pane

Status: done
Blocked by: 01
Covers: B7

## What works afterwards

A reopened pane that ran Claude Code offers **Resume…** first, with that directory's saved sessions, the latest on top.

## Done when

- [x] B7: Resume… comes first in a pane that ran a CLI, and lists that CLI's saved sessions in that directory
- [x] Nothing is chosen or started for the user, also when there is only one
- [x] End to end (window): reopen a tab that ran a stub CLI, resume
- [x] Docs: `docs/desktop-window.md`, CHANGELOG
- [x] `build.cmd check` passes, and of `build.cmd e2e` the files `resume.test.mjs` and `tabs.test.mjs`. The full window run comes with the merge

## Notes

- **Also needs `saved-sessions/tickets/03`**, which is in another spec, so `Blocked by:` can't say it.
- **Where**: `returning` in `src/tabs.rs` says for each pane which CLI's saved sessions to offer (`ReturningPane::resume`), and `Filter::of_tool` in `src/history/` leaves out the others'. In `app.js` it's `pane.resumeFrom`, `pickerItems` puts Resume… on top, and `resumeSaved(target, pane, only)` passes the CLI on to `pickSavedSession`. A tab brought back with Ctrl+Shift+Z goes the same way.
- **There is one Resume… in the list**, not two: it moves to the top. So its switch has to reach everything, and shows every CLI's in every directory. Another CLI's in this directory only: turn the switch on and type a part of the path.
- **After `claude:work`** the list has all of Claude Code's saved sessions here, each marked with its profile; the spec's Decisions say why. The pick decides which account goes on, and nothing else does.
- **For `saved-sessions/tickets/09`**: once Copilot's adapter says `resumes_saved_sessions`, Resume… comes first after Copilot CLI too, with no other change. Two tests say it doesn't yet: `a_pane_that_ran_a_cli_offers_its_saved_sessions_if_it_can_resume_one` in `src/tabs.rs`, and "Resume… isn't first" in `desktop/e2e/resume.test.mjs`.
- **A pane that ran in another directory than its tab** (a saved session picked with the switch) comes back with the tab's directory: only that is remembered. The switch finds the other one.
- Tests: `src/tabs.rs`, `src/history/mod.rs`, `desktop/e2e/resume.test.mjs` (its `restart()` from `project.mjs` ends the window and opens it again) and `desktop/e2e/tabs.test.mjs`.
