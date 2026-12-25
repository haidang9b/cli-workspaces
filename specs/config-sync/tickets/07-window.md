# 07: Config sync in the window

Status: todo
Blocked by: 06
Covers: B19, B20, B21, B22, B23

## What works afterwards

**Settings > Config sync…** shows what each CLI would get, and **Apply** writes it.

## Done when

- [ ] B19: the dialog shows the same as `cliws sync`, one CLI under the other, with what was skipped or left alone and why; Apply writes what is shown and says where the backup is
- [ ] B19: if a file or a shared file changed meanwhile, that one isn't written, and the new comparison shows
- [ ] B20: it can switch to a profile that has its own config directory, and starts without one
- [ ] B21: Claude Code's commands have a **Copy** button; nothing runs or types them
- [ ] B22: **Edit shared files** makes the missing ones and opens `shared/` with Files
- [ ] B23: nothing is compared or written until the dialog is opened, or Apply is pressed
- [ ] Unsaved changes in Settings aren't lost without a word when Config sync opens
- [ ] End to end (window): open it, look, apply, read the files; a file that changes in between; copy a command (`catchCopies()`)
- [ ] Docs: `docs/config-sync.md`, `docs/desktop-window.md`, `desktop/ui/README.md`, CHANGELOG; the milestone in CLAUDE.md. Screenshots of the dialog
- [ ] `build.cmd check` and `build.cmd e2e` pass

## Notes

- Always "Config sync" on screen: **Sync** in the review panel is git's pull and push.
- File names, server names and lines are text from files: `textContent` only.
