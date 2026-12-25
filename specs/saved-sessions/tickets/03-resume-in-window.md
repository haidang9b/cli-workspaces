# 03: Resume from the window

Status: done
Blocked by: 02
Covers: B11, B12, B13, B14

## What works afterwards

Click a workspace, pick **Resume…**, type a word of the title and press Enter: the conversation is back in a new tab.

## Done when

- [x] B12: Resume… in a workspace's menu, the + menu and an empty pane; that directory's first, a switch for all, typing filters
- [x] B12: with nothing saved there, it says so and still offers the switch
- [x] B13: opens in a new tab, or in the pane it was picked from, under the right workspace
- [x] B14: Enter after it ended resumes the same conversation
- [x] B11: one that may still be running asks first
- [x] Titles and prompts are set with `textContent`: they are untrusted text
- [x] End to end (window): a stub CLI and two saved sessions; resume the second one, end it, press Enter
- [x] Docs: `docs/history.md`, `docs/desktop-window.md`, CHANGELOG, `desktop/ui/README.md`; screenshots of the real window
- [x] `build.cmd check` and `build.cmd e2e` pass

## Notes

How it's built:

- `desktop/src/saved.rs` has the commands, not `api.rs`, which many tickets change: `read_saved_sessions` (reads the files once, when the list opens, and keeps them in memory), `saved_sessions` (which of those a query finds: `history::Filter`, so the same as `cliws history`), `check_saved_session` (as it is now: what goes on with it, its directory, and whether it may be running, or what is missing) and `resume_session` (like `open_session`). The page sends a CLI, a label (`claude:work`) and an id; `history::find` finds the one it means anew, by its whole id and by what it was marked with.
- Built on ticket 04. The profile's config directory gets to the program through `resume_session_spec`; without it, a conversation would go on under the wrong account. `find` reads the config and fails when it can't be read: without it, a config directory that several profiles share would look like the tool's own.
- When several profiles share one, the refusal has a line with a command for each. That is too much for the status bar, so a refusal of several lines gets a dialog (`choiceDialog` without choices), and its text can be selected.
- `launcher::resume_session_spec(paths, workspace, &session)` is `resume_plan` as a `SpawnSpec`: ticket 07 can use it as it is.
- The same id twice: copies in the config directories of two profiles are two lines, and the one that was picked goes on. Two in the same config directory can't be told apart: picking one says so and starts nothing, as the command does.
- `pickDialog` takes its items in three ways: `items`, which it filters by label; `find(text)`, which answers at once and can be asked again while the list is open (the jump box); and `search(text, on)`, which is asked elsewhere and answers later (this list), with `toggle` for a switch. Drawing the rows, "N more" and an Enter that came too early are the same code for all. An item's `under` is a second line.
- Gemini CLI's saved sessions are in the list without anything of their own here.
- In the page a resumed launch is `{ kind: 'tool', tool, profile, resume: id }`, so everything that knows a CLI's launch works for it, and Enter after it ended starts the same one again. The backend's `Launch` has no `resume`, and `savedLaunch` takes the id out before a layout or a remembered tab is sent there: both keep the CLI and the profile only.
- Enter after it ended never asks, also when somebody went on with the same one in another terminal meanwhile. Picking one that is open in another tab of this window asks only if it changed in the last minute, like any other.
- The directory's own list has what is inside it too, as `--project` does.
- A pane can run in another directory than its tab. Files, git and the review panel follow the tab.

For `reopen-tabs/tickets/03`, in `app.js`:

- `resumeSaved(target, pane)` is all of it: the list of `target`'s directory (`tab.target`), the question, and the start in `pane`. It resolves to false when the user picked nothing, and starts nothing when `pane` has a session by then. In an empty pane's list it is the item with the value `RESUME` (`resumeItem()`, the last one of `launchItems`): `pickerItems(pane)` is where it can go first.
- The list has every CLI's saved sessions. For only those of the CLI that ran in the pane, `saved_sessions` needs a `tool`.
- `pane.launch.resume` is the id. `rememberedTab` leaves it out (`savedLaunch`), so a pane that came back only knows its CLI and profile. Never use a saved session's title as a tab's or a pane's name: names are written to disk.

The window tests set `CLAUDE_CONFIG_DIR` and `GEMINI_CLI_HOME` for every window (`openWindow`), so none lists the user's own conversations. The CLIs of tickets 06 and 08 need the same there. `home.stub(name, title)` makes a stand-in for a CLI that says what it was started with, `withProject` has `before` for files that have to be there first, and `savedSession` and `savedByGemini` in `resume.test.mjs` make up a conversation.

The full window run: 59 of 59 passed, with a correction of `desktop/e2e/window.mjs` (how windows are closed and their directories deleted) that isn't in this commit. Without it, a run before that hung in the cleanup of `tabs.test.mjs`, and the stash test in `git.test.mjs` timed out in it: the review panel's `refresh()` starts over when it is asked meanwhile, which is older than this ticket. Alone, that test passed.
