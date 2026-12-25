# 05: Tags and remotes

Status: done
Blocked by: 01
Covers: B23, B24, B27

## What works afterwards

The ⋯ menu makes, pushes and deletes tags, and adds, fetches and removes remotes.

## Done when

- [x] B23: with and without a message, at a commit, push, delete here and on a remote
- [x] B24: add and fetch, remove; an address with a login in it is refused; fetch all and prune
- [x] B27: no `--force`, `--amend`, `--no-verify` or `branch -D` anywhere
- [x] End to end (window): a tag on a commit in History
- [x] Docs: `docs/review.md`, `docs/safety.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- Tests: `src/git/remotes.rs`, `desktop/e2e/git.test.mjs`.
