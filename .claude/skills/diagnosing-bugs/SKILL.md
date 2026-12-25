---
name: diagnosing-bugs
description: Get a hold on a hard bug in CLI Workspaces, one that happens only sometimes, only on one computer, is about speed or memory, or came back after a fix. Finds a quick check that shows it reliably, then narrows it down. Use for those, or when investigate can't reproduce a bug. For an ordinary bug use investigate, and to repair one use fix.
argument-hint: "<what goes wrong, and when>"
---

# Diagnose a hard bug

A hard bug is one you can't see on demand. So the work is **making it show itself**: one command that is red because of this bug, gives the same answer each time, and takes seconds. With it, the cause is a matter of halving. Without it, reading code only gives you stories.

Like `investigate`, this changes nothing. Scripts and output go in `target/` or a temp directory, and temporary prints get `[probe]`.

## 1. Is it ours?

If a CLI is involved, run it by hand in Windows Terminal. If it happens there too, it's the CLI's own bug: say so and stop, because we never change a tool. Then find where it stops happening: a plain shell instead of the CLI, `cliws` or the TUI instead of the window. That tells the core library, a surface and the tool apart before you read a line.

## 2. Make it show itself

**It happens only sometimes.** Count first: "7 of 50" is a symptom, "sometimes" isn't. Build once with `build.cmd test --no-run`, then loop the program it names, because cargo is slow:

```bash
fails=0; for i in $(seq 50); do <command> || fails=$((fails+1)); done; echo "$fails of 50"
```

Then push the number up until it nearly always fails: more items, less time between two steps, several at once, a busy machine, a sleep at the place you suspect. What moves the number is a clue. Where luck comes in here:

- the order of a `HashMap`, two things with the same time in `state.json` (it counts in seconds), files listed in the order the disk gives them;
- the threads of a session: reader, writer, batching, and the poll for exits;
- the page: a list redrawn between press and release loses the click (`steady` in `reviewparts.js`), and an answer can arrive after the tab was closed;
- two cliws at once, or a CLI, writing the same file.

**It's slow, or it grows.** Measure before you explain. A release build (`build.cmd release`, `build.cmd app`), the same input, ten runs, the middle value, written down. Then change the size of the input: does the time follow it, or its square? Then halve: which step has the time? Suspects are a git process on every poll, a sync Tauri command (it blocks the window), a redraw for every piece of output, and a huge or slow directory. "It feels faster" is no result, a number before and after is.

**It happens only on their computer.** List what differs: `cliws --version` (it names the commit), `cliws doctor`, the Windows and WebView2 version, how the CLI was installed (npm shim or exe), the path (OneDrive, network drive, spaces, `ế`, very long), the antivirus. Bring one difference at a time over here, with `CLIWS_HOME` in a scratch directory and a stub on PATH, until it breaks here too.

**It used to work.** Find a good version, starting with the release tags, and run `git bisect run` with your command in a worktree of its own. Remove that worktree afterwards.

**It came back after a fix.** Run that fix's test. If it's green while the bug is there, it tests something else: compare it with what the user really does. The fix was probably made where the bug showed, or there's a second way to get there.

**Only a person can see it.** Try the window test's screenshots first (`desktop/e2e/window.mjs`). If it takes the user's own login or eyes, give them short numbered steps and one question to answer at each. Never type into their session, and don't ask for output that shows a conversation.

Whatever you show or ask for: tokens, env values and conversations are left out, with `<REDACTED>` in their place.

## 3. Before you go on

- [ ] One command, and you **ran** it. Show it with its output.
- [ ] It's red for what the user described, not for something nearby.
- [ ] Same answer each time, or a known rate that's high enough to work with.
- [ ] Seconds, not minutes.

If you can't get there, **stop**. Say what you tried, what you ruled out, and what would help: a log with `CLIWS_LOG=debug`, a setting to try, a screen recording. Don't offer a cause.

## 4. Narrow it, then prove it

Take things away one at a time and run it again, until everything left is needed. Then go on with `investigate` from its step 3 (call the Skill tool with it if it isn't loaded): possible causes, proof by switching the symptom off and on, and its report, ending in `/fix`.

Two things are different for hard bugs:

- **One green run proves nothing when it only fails sometimes.** Run three times as many as it took to see one failure: it failed 1 in 10, so 30 green in a row.
- **No seam can show it?** Then that's part of the report: the code's shape hides the bug. Name what would have to change for a test to reach it, and suggest `/improve-codebase-architecture <that area>` for after the fix.
