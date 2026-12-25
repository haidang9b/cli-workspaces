# 03: Merge, rebase, and settle conflicts

Status: done
Blocked by: 01
Covers: B14, B15, B16, B17, B18

## What works afterwards

Branches are merged and rebased from the ⋯ menu, commits cherry-picked and reverted from History. When git stops halfway, a bar says what it is doing and continues, skips or aborts, and every conflict has buttons to accept a side.

## Done when

- [x] B14: merge; rebase, and how many pushed commits it would change
- [x] B15: a pull with new commits on both sides changes nothing by itself
- [x] B16: cherry-pick and revert, of a merge too
- [x] B17: what is unfinished, how far, also when started in a terminal; continue, skip, abort
- [x] B18: one conflict or the whole file; not when the file changed since; not in a CLI's own directory
- [x] End to end (window): merge, abort, merge again, settle both ways, continue; the warning before a rebase
- [x] Docs: `docs/review.md`, `GLOSSARY.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- Tests: `src/git/operation.rs`, `conflicts.rs`, `actions.rs`, `src/files/mod.rs`, `desktop/e2e/git.test.mjs`.
- Settling a conflict rewrites a file, so it goes through `files::guard`, like discarding does.
