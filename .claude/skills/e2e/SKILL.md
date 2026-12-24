---
name: e2e
description: Write or extend an end-to-end test for CLI Workspaces that runs the real cliws command, the real TUI or the real desktop window. Use for every feature someone can use, when a bug got past the other tests, or when the user asks for an e2e test.
argument-hint: "<what a person does, and what they should see>"
---

# End to end

One test follows one person through one job in the **real program**: what they type or click, what they see, what is saved. The details (bad input, odd cases) belong in tests at a lower seam, see `specs/test-seams.md`.

## Pick the place

| Surface | File | Drives | Run it |
|---|---|---|---|
| `cliws` commands | `tests/cli_e2e.rs` | the real binary: arguments, output, exit code, files | `build.cmd test --test cli_e2e <name>` |
| TUI | `tests/tui_e2e.rs` | the real binary in a PTY: keys and the screen | `build.cmd test --test tui_e2e -- --nocapture` |
| Window | `desktop/e2e/*.test.mjs` | the real `cliws-app`: mouse, keys, screenshots | `build.cmd e2e` |

A feature on several surfaces gets one in each, where it's used differently. Look at the tests that are there first: adding a step to a journey often beats writing a new one. The TUI and the window are slow to start, so keep those few.

## Write it

1. Say the journey in one sentence. It becomes the test's name: `a_workspace_from_saving_it_to_removing_it`.
2. Use the helpers in the file: `Home::cliws` and `Home::stub`, `Driver`, `openWindow`. Extend a helper instead of going around it.
3. **Act like a person.** Type, click, run the command. In the window, `look` and `tabs` are only for looking. Never call the app's own functions to get somewhere faster.
4. **Check what a person would notice**: the text, the exit code, what's still there after a restart. Then what's on disk, if the feature saves something. And what must *not* have happened: nothing started by itself, no secret in the config or the logs.
5. **Wait for something to appear**, never for an amount of time.
6. **Stay inside the sandbox.** `CLIWS_HOME` in a temp dir, a WebView2 folder of its own, everything removed at the end, and only processes the test started are stopped.
7. **No AI CLI**, no login, no network. Where one has to start, use a stub on PATH with its name.

## Prove it can fail

A test that has never been red proves nothing.

- New feature: write it first and see it fail, because the feature isn't there.
- Feature that exists already: break the line that matters, run it, **see it fail**, and put the line back. `git diff` has to show no leftovers.

Then run it three times in a row. One that fails now and then is worse than none: find out what it should have waited for.

Report the journey, the red and the green result, and what it doesn't cover. For the window, give the path of the screenshot (`target/e2e/`).
