# 02: Edit a file, without ever writing over someone else's change

Status: done
Blocked by: 01
Covers: B17, B18, B19, B20, B21, B23, B24, B42

## What works afterwards

Typing in a document saves it. When a CLI changed the file meanwhile, the user decides.

## Done when

- [x] B18: a save with an old stamp writes nothing and says so; Overwrite writes
- [x] B20: line endings, byte order mark and last line survive; mixed endings are read-only at first
- [x] B21: the endings of a new file
- [x] End to end (window): type, wait, the file on disk has it; change it from outside, it follows; change it from outside while typing, the banner, and each of its choices; settings are remembered; closing the window saves
- [x] Docs: `docs/files.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- B18 also holds for one file open in two workspaces. They shared a text at first, and an old one could be saved over a CLI's change.
- Line endings that become mixed while the file is on show lock it too, until the user agrees.
