---
name: investigate
description: Find the root cause of a bug in CLI Workspaces and prove it, without fixing it. Use when something is broken, slow or odd and the cause isn't known yet, or when the user asks why something happens.
argument-hint: "<what goes wrong>"
---

# Find the cause

The result is a **proven cause**, not a fix. Leave the code as you found it.

## 1. Pin down the symptom

Write down what happens, what should happen, and since when. Use the user's words for the symptom: a similar failure nearby is a different bug. If something you need is missing, look first (logs, config, code, history), and ask only for what you can't find.

## 2. Reproduce it with one command

Until one command shows this exact symptom, don't read code to build theories. Try from the top:

1. A test at a seam from `specs/test-seams.md`, run with `build.cmd test <name>`.
2. The real `cliws` with `CLIWS_HOME` set to a scratch directory, and a config that has what the user's has.
3. The TUI in a PTY, as `tests/tui_e2e.rs` does it. The window, as `desktop/e2e/` does it.
4. `CLIWS_LOG=debug`, then the log in `<CLIWS_HOME>/data/logs/`.

It should be quick, give the same answer every time, and check the symptom itself, not just "it didn't crash". Something that fails only sometimes: run it in a loop until you know how often, and make that number go up.

Then make it **small**: take away config, steps and input one at a time, and keep what's needed for it to fail.

**If you can't reproduce it, stop there.** Say what you tried, and what would help (a log, the config without private parts, the exact steps). Don't guess a cause.

## 3. Explain it

1. When did it start? `git log -S<text>`, `git log -L`, or `git bisect run` with your command, in a separate worktree so this one stays put.
2. List two to four possible causes, most likely first. Each one says what you'd see if it were true: "if it's X, then Y changes when I do Z". A cause that predicts nothing isn't one.
3. Test them one at a time, changing one thing each time. Mark temporary prints with `[probe]`.
4. Keep asking why until the answer is a decision in the code, not another symptom. "The list is empty" isn't a cause. "The filter compares paths before `strip_verbatim`" is.

Usual suspects here: `\\?\` paths, letter case and `/` against `\`; `.cmd` shims and PATHEXT; ConPTY waiting for a cursor answer; a **folder** mixed up with a **directory**; `config.toml` edited by hand while the app is open; two cliws at once; CRLF.

## 4. Prove it

You know the cause when you can switch the symptom **off and on**: change only that line and the command goes green, put it back and it goes red. Then check that it explains *everything* that was reported. If something is left over, there's a second cause.

## 5. Report, and leave no trace

Remove every probe and trial change (`git diff` shows none of yours). Never show tokens, env values, or what a user's conversations say. Then report:

- **Symptom**, in one line, and how to reproduce it: the command and its output
- **Cause**: `file:line`, why it does this, and since which commit if you know
- **Proof**: what switched it off and on
- **Ruled out**: the other causes, and how
- **Also affected**: other places with the same mistake
- **The test that would have caught it**: the seam, a name, and its code, ready for `/fix`

End with the next step: `/fix`. Don't start on it unless you were asked to fix the bug as well.
