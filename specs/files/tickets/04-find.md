# 04: Find a file by name, or by what's in it

Status: done
Blocked by: 01
Covers: B11, B12

## What works afterwards

Typing filters the names in the whole directory; Ctrl+Enter searches the contents.

## Done when

- [x] B11: matches from directories that aren't open; ignored files aren't listed; works outside a repository
- [x] B12: plain text, regular expression, case, one folder; a wrong expression says why; results are capped
- [x] B14: a login file is never in the results
- [x] End to end (window): filter, open; search, open at the line
- [x] Docs: `docs/files.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- Searching by name leaves out login files as well, although only their names would show.
