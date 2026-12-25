# 05: Read and edit Markdown as a page

Status: done
Blocked by: 02
Covers: B29, B30, B31, B32, B33, B34, B35

## What works afterwards

A Markdown file opens as a page. Double-click a block to change it.

## Done when

- [x] B30: editing a block changes only its lines in the file
- [x] B33, B34: no request leaves the window; scripts and handlers in the file do nothing
- [x] End to end (window): open, edit a block, tick a task, switch to text and back, a diagram, a link to another file
- [x] Docs: `docs/files.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- Undo (Ctrl+Z on a page) was added to B30: a click changes the file, so it has to be possible to take it back.
- Not shown as a page, only as text: link definitions, HTML comments and footnotes.
