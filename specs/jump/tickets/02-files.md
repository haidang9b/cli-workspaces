# 02: Jump to a file

Status: done
Blocked by: 01
Covers: B5, B6, B7

## What works afterwards

The same box finds `render.rs` in the active tab's directory and opens it in Files.

## Done when

- [x] B5: finds by name and by parts of the path; Enter opens Files at that file
- [x] B6: slow results come in below, and the selected row stays selected
- [x] B7: login files aren't listed
- [x] Results of an older search never replace those of a newer one
- [x] End to end (window): jump to a file in a directory with many
- [x] Docs: `docs/desktop-window.md`, `docs/files.md`, CHANGELOG
- [x] `build.cmd check` passes, and every test of `build.cmd e2e` (52 of 52, see Notes)

## Notes

- Files come from `files::search::find` as it was: it already matches every word anywhere in the path. Nothing changed in the core, so Ctrl+P in Files finds the same. It minds accents, unlike the rest of the box: `da nang` doesn't find `Đà Nẵng.md`.
- `createFileSearch` in `jump.js` runs one search at a time, 150 ms after the last key. The files on show always belong to the text in the box, so they leave for a moment while someone types. Keeping the old ones would have moved the selected row, or left a worse match selected.
- At most 50 files are listed, with a line that there are more. `\` in what is typed counts as `/`.
- Decided while building: Enter before anything is listed opens the first file that comes in, unless something else is typed. Otherwise a name typed quickly, then Enter, would do nothing.
- The files are those of the tab that was in front when the box opened. If it closes, they leave the box.
- Opening a file from outside `files.js`: `review.openFile(path, options)`, with the path from the directory on show. It passes `options` on to `Documents.open`, so `{ line }` works too.
- The clean full run of `build.cmd e2e` was after the merge, and with a correction of the test helper (`desktop/e2e/window.mjs`) that is committed separately. Before it, 45 to 50 of 52 passed on a busy computer: the last answer of a window that closes got lost, a killed window kept its files, and a window opened again too soon ended with 101. None of it was in the jump box.
- Found on the way, not fixed, older than this ticket: `refresh()` in `review.js` goes round again as long as it was asked again meanwhile, which app.js does every 3 s. When one load takes longer than that, `caughtUp` never comes. In a slow repository, "Stashing…" and Rename then stay open, and a commit that was taken back doesn't give its message back, although git is done.
