# Markdown is edited one block at a time, not in a WYSIWYG editor

2026-12-25

Markdown opens as a page, and people expect to edit it there. The usual way is a WYSIWYG editor (ProseMirror and its relatives): it parses the whole file into its own model and writes the whole file back from it. That changes list markers, table padding, line wraps and unknown syntax in places nobody touched, and the Markdown files in these directories are mostly `CLAUDE.md`, `AGENTS.md` and specs, where a CLI and git both notice. So the page edits **one block at a time as Markdown source**, and saving replaces only that block's lines: every other byte stays as it was. The price is no typing straight into rendered text and no cell-by-cell table editing. Orca's answer, refusing to open files its editor can't preserve, needs a list of what is safe that is never finished.
