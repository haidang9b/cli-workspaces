# 09: See what git knows about a document, and comment on it

Status: done
Blocked by: 02
Covers: B25, B26, B27, B28

## What works afterwards

Changes compares a document with the last commit, the line under it says who last changed the cursor's line, and any line can get a review comment.

## Done when

- [x] B25: a file as it was committed, text and bytes; one that isn't in the commit
- [x] B26: the commit of a line; a line nobody committed yet
- [x] End to end (window): Changes and back, the commit of a line, a comment that Copy review includes, a file opened from the review panel
- [x] Docs: `docs/files.md`, `docs/review.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- A comment needs a repository, because the review belongs to one. The spec says so now (B28).
