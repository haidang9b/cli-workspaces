# Test seams

A seam is a public place to watch behavior from, without reaching inside. A spec picks its seams from this list, and `/build` writes tests only there. **Use the highest one that can see the behavior, and as few as possible.** If none fits, say so in the spec and agree on a new one before building.

| Seam | Use it for | Test through | Example to copy |
|---|---|---|---|
| **Core functions** | Workspaces, folders, config, state: anything the CLI, the TUI and the window share | The library call, then load the config or state again and check that. `Paths::under(tempdir)` | `src/workspaces.rs`, `src/folders.rs` |
| **Launch plan** | What would be started: program, args, env, directory | `launcher::plan` / `session_spec`: they return the plan and start nothing | `src/launcher.rs` |
| **Adapter** | One tool's facts: paths, env vars, session files | The `Adapter` trait, with files under a temp home. Sample files go in `tests/fixtures/<tool>/`, scrubbed of real content | `src/adapters/mod.rs` |
| **Git** | What we read from a repository | `git::status` / `git::repo_info` on a real repository made in a temp directory; skipped when git is missing | `src/git/mod.rs` |
| **TUI keys and state** | What a key or click does | `App::on_key` and friends, then the public state | `src/tui/app.rs` |
| **TUI frame** | What the TUI looks like | An `insta` snapshot of a `TestBackend` frame | `src/tui/render.rs` |
| **Desktop sessions** | Output, exits and closing in the window's backend | `Sessions` with a test `Channel` | `desktop/src/sessions.rs` |
| **End to end: commands** | A person's way through `cliws ...` | The real binary: output, exit code, files. A stub on PATH stands in for a CLI | `tests/cli_e2e.rs` |
| **End to end: TUI** | The same in `cliws tui` | The real binary in a PTY. Slow, so keep them few | `tests/tui_e2e.rs` |
| **End to end: window** | The same in the window, and anything that exists only in `desktop/ui` | The real `cliws-app`, with mouse and keys. Not part of `build.cmd check`: it opens a window | `desktop/e2e/workspaces.test.mjs` |

**Every new feature needs tests**: each behavior at the seam that fits, plus one end-to-end journey on every surface where someone can use it. **Every fix needs one** that failed because of the bug.

`desktop/ui` has only end-to-end tests, so put logic worth pinning down in the core library, where a faster test can reach it.

## Running them

From PowerShell or cmd. From the Bash tool, wrap it: `cmd.exe //d //c ".\\build.cmd test <name>"`.

```cmd
.\build.cmd test <name>                          :: the core crate: tests whose name contains <name>
.\build.cmd test -p cli-workspaces-app <name>    :: the desktop crate: plain "test" doesn't include it
.\build.cmd test --test tui_e2e -- --nocapture   :: the whole TUI, showing its screens
.\build.cmd test --test cli_e2e <name>           :: the real cliws commands
.\build.cmd e2e                                  :: the real window (a few minutes, two windows at a time)
.\build.cmd check                                :: everything except the window, plus fmt and clippy
```

Look at the count: a misspelled `<name>` runs 0 tests and still says `ok`.

**Snapshots.** A changed frame fails and leaves a `.snap.new` file next to the old one in `src/tui/snapshots/`. Read the difference first. If the new frame is what the spec asks for, replace the `.snap` with it (`cargo insta` isn't installed; `INSTA_UPDATE=always` on that one test does the same). Never commit a `.snap.new`.

## What makes a test worth keeping

- **It names a behavior**, like the ones here: `several_workspaces_can_share_a_folder`, `set_rejects_a_bad_color_and_keeps_the_old_one`.
- **It survives a refactor.** It checks what a caller sees, not which helper ran.
- **The expected value comes from the spec** or a worked example, never from repeating the code's own calculation.
- **It covers the refusal too.** Most rules here are about what must *not* happen: the bad color is refused *and* the old one is kept.
- **It never touches the real home directory.** Every path comes from `Paths::under`. `Paths::from_env` in a test is only for finding `git`.
- **It works without the tools.** No test may need `claude`, `gemini` or the others installed, or start them. Use a stub.

## The real window

`build.cmd e2e` builds the app and runs `desktop/e2e/*.test.mjs` with Node's own test runner (Node 22 or newer, nothing to install). Each test opens its own window with its own config and WebView2 folder, and closes only that one, so tests can run at the same time: `describe` with `{ concurrency: WINDOWS }`, two unless `CLIWS_E2E_WINDOWS` says otherwise. The files run one after the other. More at once takes the whole processor from whoever works on the computer, and then tests fail because nothing answers in time. The window finds no saved sessions but those a test puts in `home.claude`, `home.gemini` and `home.copilot`, and `home.stub(name, title)` makes a stand-in for a CLI (see `resume.test.mjs`). `project.mjs` opens one on a directory with files. `window.problems` lists what went wrong in the page, and what the CSP refused. The clipboard is the user's: a test that copies calls `catchCopies()` first, which keeps the text in the page. Files copied in Files go to `home.clipboard`, a file with a path on each line that stands in for the real clipboard (`CLIWS_CLIPBOARD`, debug builds only). The real one is tested in `tests/clipboard.rs`, on a window station that isn't the user's: a program started from there would be back on theirs. So is the browser: `catchOpens()` keeps **Open in browser** from opening a page, and `opened()` says what was picked. `resize(760, 440)` gives the page the size it has in a small window. `leave()` minimizes the window as if the user went to another program, and `comeBack()` brings it back. `watchCalls(command)` keeps what the page asks of the backend, for what the page itself doesn't show, such as the taskbar. Screenshots go to `target/e2e/`, with a `failed-<what>.png` when a wait times out.

To look around by hand, use `build.cmd run-app`, or the exe with the variables that `openWindow` in `desktop/e2e/window.mjs` sets. Without its own `WEBVIEW2_USER_DATA_FOLDER`, a test window fails to start while the user's is running. `window.cliws.tabs()` shows the state of every tab, `window.cliws.documents()` the open documents.

A UI ticket is finished with **screenshots of the real window**. One meant to be published has demo workspaces, and no personal names or paths.
