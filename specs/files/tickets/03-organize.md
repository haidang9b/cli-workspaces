# 03: Make, rename, move and delete files in the tree

Status: done
Blocked by: 01
Covers: B7, B8, B9, B10

## What works afterwards

The tree's menu, F2, Delete, and drag and drop.

## Done when

- [x] B7, B9: a taken, empty or impossible name is refused and nothing is overwritten
- [x] B8: the directory itself can't be deleted, nor anything outside it
- [x] End to end (window): new file, rename, move by dragging, delete asks and Cancel keeps it, copy relative path
- [x] By hand: a deleted file is in the Recycle Bin
- [x] Docs: `docs/files.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- By hand on 2026-12-25: a deleted file was in the Recycle Bin.
- Copying is tested with the page's `writeText` replaced (`catchCopies`): the clipboard is the user's.
- The browser cancels a drop when the row under the pointer is replaced, so the tree doesn't redraw while files are held over it. It showed up as one failed test in forty.
