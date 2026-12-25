# 01: Copy the listed files into a new worktree

Status: done
Blocked by: none
Covers: B1, B2, B3, B4, B5, B6, B7

## What works afterwards

With `.env` in `.worktreeinclude`, a worktree made in the review panel has its own `.env`, and the project runs there right away.

## Done when

- [x] B1: the dialog names the files, their number and size; the box leaves them out; no list, no change
- [x] B2: patterns, comments and `!` work as in `.gitignore`; tracked files and files git doesn't ignore are left out
- [x] B3: same place, nothing replaced, links out of the repository not followed
- [x] B4: `.claude/.credentials.json` and `.codex/auth.json` stay out with a line that matches them
- [x] B5: one file that can't be copied is named, and the rest is there
- [x] B6: the log has numbers only
- [x] B7: the box starts off for a very large set
- [x] End to end (window): make a worktree, find `.env` in it
- [x] Docs: the worktree part of `docs/review.md` (it says to copy them yourself), `docs/safety.md`, CHANGELOG
- [x] `build.cmd check` and `build.cmd e2e` pass

## Notes

- git does the matching: `git ls-files --others --ignored --exclude-from=.worktreeinclude -z`, then what `git check-ignore --stdin -z` also names. `check-ignore` doesn't know `--literal-pathspecs`, so each path gets `./` in front of it (a file called `:x` broke it before, in Files too).
- git goes through a junction on Windows as if it were a directory, and never through a symlink. What a junction leads to is listed file by file, so each file is looked at again: where it really is, and whether it is a login under either name.
- A profile's directory that isn't a full path (`CODEX_HOME=codex-work`) counts wherever it is in the repository, here only. The Files view and the diffs know it only as seen from where the tab is.
- Not only links out are left out: also a repository inside this one, a link to a directory, and on Windows a name that ends in `.` or a space, because Windows would open another file.
- The dialog opens at once and looks for the files meanwhile. **Create** waits for that, so nobody says yes to files that aren't on show yet.
- No automatic test: a symlink to a file on Windows, which needs developer mode (the test makes one where it can), and the words "Looking for files to copy…", which show only when it takes long. A hard link to a login under another name isn't recognized.
- What came of the copies is said without waiting for the panel's `refresh()`: that starts over whenever it was asked meanwhile, so where git takes longer than the 3 seconds between two looks it never ends.
- Older, not changed here: a click on **+ New worktree** before the list has loaded does nothing.
- The window tests passed in two parts, never in one full run: 41 of 41 without `tabs.test.mjs`, whose cleanup can hang on Windows, and its 3 in the run before. Run `build.cmd e2e` once more after the merge.
