# 01: Switch, make, rename and delete branches

Status: done
Blocked by: none
Covers: B1, B2, B3, B4, B5, B6, B7, B8, B9, B25, B26, B28

## What works afterwards

A click on the branch, in the status bar or at the top of the review panel, lists what can be checked out. Changes that are in the way are stashed or taken along, whichever the user picks.

## Done when

- [x] B2: a local branch, a remote one (makes the local one that follows it), a tag, a commit
- [x] B3: in the way: nothing changes until asked; stash; take along, with conflicts; a switch that fails puts the changes back
- [x] B4: a branch open in another worktree isn't checked out twice
- [x] B5: commits on no branch are counted
- [x] B6: a new branch follows nothing; taken and bad names are refused
- [x] B7: a branch with commits of its own, or the one checked out, isn't deleted
- [x] B8, B9: delete on the remote; which remote to push to
- [x] B25: make a repository
- [x] End to end (window): from the status bar with the panel closed, changes taken along, a new branch, rename, delete, an error that opens the panel, unsaved text saved first, a new repository
- [x] Docs: `docs/review.md`, `docs/desktop-window.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- Tests: `src/git/branches.rs`, `remotes.rs`, `desktop/e2e/git.test.mjs`.
- One session built all five tickets, so the tests were written per module and not per ticket.
