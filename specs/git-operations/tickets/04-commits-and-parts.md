# 04: Commit in more ways, undo, and stage a part of a file

Status: done
Blocked by: none
Covers: B19, B20, B21, B22

## What works afterwards

The arrow next to Commit has more ways to commit. Blocks and single lines are staged, unstaged and discarded. The last commit can be taken back.

## Done when

- [x] B19: commit everything, signed off
- [x] B20: undo; refused for a pushed commit, a merge, and another commit than the one shown
- [x] B21: sync pulls, then pushes
- [x] B22: a block or lines; nothing when the file changed since; a last line without a line break; not in a CLI's own directory
- [x] End to end (window): stage a block, unstage it, stage one line, discard a block after a question; undo with the message back; commit everything
- [x] Docs: `docs/review.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- Tests: `src/git/actions.rs`, `partial.rs`, `src/files/mod.rs`, `desktop/e2e/git.test.mjs`.
- In a big repository the panel shows the result of a click a moment later. Refusing clicks until then lost them, so only what decides by the panel's state waits.
