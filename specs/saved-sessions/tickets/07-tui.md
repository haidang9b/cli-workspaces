# 07: Resume from the TUI

Status: done
Blocked by: 02
Covers: B15

## What works afterwards

In `cliws tui`, a workspace's menu has **Resume…**, with the same list as the window.

## Done when

- [x] B15: that directory's saved sessions, a key that shows all of them, typing filters, Enter opens a tab
- [x] The list is read off the UI thread
- [x] End to end (TUI): resume with a stub CLI
- [x] Docs: `docs/tui.md`, `docs/history.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

How it's built:

- `src/tui/resume.rs` has the list (`ResumeList`) and its thread. The thread reads the files once, finds what was typed and looks again at the one that was picked, so nothing of that runs on the UI thread. The list only asks (`Ask`) and takes the answers (`Msg::Resume`). Closing the list ends the thread, and an answer to a closed list, or to an older question, is ignored.
- Moved from `desktop/src/saved.rs` to the core, for both: `history::page` (what a list shows, with its tests) and `history::check` (whether the one that was picked can be resumed now, and what goes on with it). `state::short_ago` was there twice. `history::may_be_running_question` is the command's question, asked here too. The directory of a `history::Item` has no control characters anymore, as its title already had none.
- Which workspace a tab belongs to (`App::target_in`) is the window's rule, `resumeSaved` and `targetForDir` in `app.js`, written again: the window decides it in the page.
- `Tab::saved` is what a tab goes on with, so that `r` resumes the same one again, without the question, like Enter in the window. It doesn't read the files again: `resume_session_spec` still says when the directory or the CLI is gone, and with a saved session that is gone the CLI itself says so.
- The question takes only `y` or `n`, unlike the TUI's other questions, where Enter is a yes: a second Enter on the list would answer it.
- What is missing is shown in a box (`Popup::Message`), not in the status bar, which cuts off paths and has one line. It isn't logged.
- The log had a tab's name when its program ended (`session ended`). That is the program's own title, and Claude Code's says what a conversation is about. It logs what was started now (`shop: claude`). Older than this ticket; the end-to-end test found it.

For `saved-commands/tickets/04`:

- The Open menu's values are `OpenItem`: a command is `OpenItem::Start(Launch::Command { .. })`, added in `App::open_menu` before `OpenItem::Resume`, which stays last. The frame is in the snapshot `a_workspaces_menu`.
- `tests/tui_e2e.rs`: `env(home)` is what every `cliws` there runs with. It moves the directory of every CLI into the test's own, also of those that are added later (ticket 08), and finds `home/bin` first. `stub_clis` puts a stand-in for each CLI there, `cliws(home, args)` runs a command, and `resume_in(workspace)` goes through the menu with the keys.

Window tests: `desktop/src/saved.rs` and `api.rs` changed, so `resume.test.mjs` was run (8 of 8 passed). The full `build.cmd e2e` comes with the merge.
