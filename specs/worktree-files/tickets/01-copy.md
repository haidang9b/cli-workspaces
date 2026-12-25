# 01: Copy the listed files into a new worktree

Status: todo
Blocked by: none
Covers: B1, B2, B3, B4, B5, B6, B7

## What works afterwards

With `.env` in `.worktreeinclude`, a worktree made in the review panel has its own `.env`, and the project runs there right away.

## Done when

- [ ] B1: the dialog names the files, their number and size; the box leaves them out; no list, no change
- [ ] B2: patterns, comments and `!` work as in `.gitignore`; tracked files and files git doesn't ignore are left out
- [ ] B3: same place, nothing replaced, links out of the repository not followed
- [ ] B4: `.claude/.credentials.json` and `.codex/auth.json` stay out with a line that matches them
- [ ] B5: one file that can't be copied is named, and the rest is there
- [ ] B6: the log has numbers only
- [ ] B7: the box starts off for a very large set
- [ ] End to end (window): make a worktree, find `.env` in it
- [ ] Docs: the worktree part of `docs/review.md` (it says to copy them yourself), `docs/safety.md`, CHANGELOG
- [ ] `build.cmd check` and `build.cmd e2e` pass

## Notes

- To try: `git ls-files --others --ignored --exclude-from=.worktreeinclude -z`, then keep what `git check-ignore --stdin -z` also names.
- Copying can take a while: off the UI thread, and the dialog shows that it is busy.
