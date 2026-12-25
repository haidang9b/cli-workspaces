# 02: Put changes aside and bring them back

Status: done
Blocked by: 01
Covers: B10, B11, B12, B13

## What works afterwards

The ⋯ menu stashes changes. Stashes are listed under the changed files, show what is in them, and can be applied, popped and dropped.

## Done when

- [x] B10: changes of known files, new files too, or only what is staged; nothing to stash is said
- [x] B11: the list, and the files of a stash with the new ones
- [x] B12: apply keeps it, pop drops it, a conflict keeps it
- [x] B13: the one that was clicked is used when the list changed meanwhile; one that is gone is said
- [x] End to end (window): stash with a message, look into it, apply, pop, drop after a question
- [x] Docs: `docs/review.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- Tests: `src/git/stash.rs`, `desktop/e2e/git.test.mjs`.
