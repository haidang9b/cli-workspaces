# 01: Browse the tab's directory and read a file next to the terminal

Status: done
Blocked by: none
Covers: B1, B2, B3, B4, B5, B6, B13, B14, B15, B16, B22, B43

## What works afterwards

Ctrl+Shift+E shows the directory of the tab you're in. Directories open, the tree keeps up with what a CLI does, names have git's colors, and a click shows the file with colored code.

## Done when

- [x] B2, B3, B4: listing: order, limit, chains, a directory that can't be read
- [x] B13: `..`, absolute paths and links that lead out are refused, for reading and for writing
- [x] B14: every adapter's login files are refused; the rest of its config directory is read-only
- [x] B22: not UTF-8 is read-only; binary and too big aren't text
- [x] B6: marks for new, modified, staged, conflicted and ignored
- [x] End to end (window): open the panel, open a directory, a file made meanwhile appears, open a file, nothing reached the session
- [x] Docs: `docs/files.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- Tests: `src/files/guard.rs`, `tree.rs`, `text.rs`, `desktop/e2e/files.test.mjs`.
- The audit found ways around B14, each with a test now: a config directory named by the CLI's own variable (`CODEX_HOME`), moving or deleting a directory that holds one, a login under an unknown name in a known directory, and results behind a link that leads out.
- One session built all nine tickets, so the tests were written per module and not per ticket.
