# 07: Read and edit CSV as a table

Status: done
Blocked by: 01
Covers: B40

## What works afterwards

CSV and TSV files open as a table with editable cells.

## Done when

- [x] B40: editing a cell, a row or a column leaves every other byte alone: quotes, CRLF, byte order mark, no last newline
- [x] B40: comma, semicolon and tab are recognized; from 1 MB on it's read-only and paged
- [x] End to end (window): edit a cell, add a row, sort without changing the file
- [x] Docs: `docs/files.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- Pasting many cells wrote the file once per cell at first. Now it's one write, or none.
- Ctrl+Z right after an edit waits until that edit is written. Before, it took back nothing, or an older one.
