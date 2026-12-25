# 06: Look at images, PDFs, sound, video and HTML

Status: done
Blocked by: 01
Covers: B36, B37, B38, B39

## What works afterwards

These files open as what they are.

## Done when

- [x] End to end (window): an image with its size, a PDF, a sound, a file that can't be played, an HTML page whose script doesn't run
- [x] Docs: `docs/files.md`, `docs/safety.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- The PDF frame can't have a sandbox, or the web view's PDF viewer doesn't start. So the backend looks at the first bytes: a web page named `.pdf` would run its scripts there.
- By hand on 2026-12-25: the PDF itself is drawn. **Not checked**: that a real video plays smoothly. The tests play a sound and open a broken video.
