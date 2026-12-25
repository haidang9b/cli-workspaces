# 07: Config sync in the window

Status: done
Blocked by: 06
Covers: B19, B20, B21, B22, B23

## What works afterwards

**Settings > Config sync…** shows what each CLI would get, and **Apply** writes it.

## Done when

- [x] B19: the dialog shows the same as `cliws sync`, one CLI under the other, with what was skipped or left alone and why; Apply writes what is shown and says where the backup is
- [x] B19: if a file or a shared file changed meanwhile, that one isn't written, and the new comparison shows
- [x] B20: it can switch to a profile that has its own config directory, and starts without one
- [x] B21: Claude Code's commands have a **Copy** button; nothing runs or types them
- [x] B22: **Edit shared files** makes the missing ones and opens `shared/` with Files
- [x] B23: nothing is compared or written until the dialog is opened, or Apply is pressed
- [x] Unsaved changes in Settings aren't lost without a word when Config sync opens
- [x] End to end (window): open it, look, apply, read the files; a file that changes in between; copy a command (`catchCopies()`)
- [x] Docs: `docs/config-sync.md`, `docs/desktop-window.md`, `desktop/ui/README.md`, CHANGELOG; the milestone in CLAUDE.md. Screenshots of the dialog
- [x] `build.cmd check` and `build.cmd e2e` pass

## Notes

- Always "Config sync" on screen: **Sync** in the review panel is git's pull and push.
- File names, server names and lines are text from files: `textContent` only.
- What the page gets is `sync::Comparison`, built in the core next to the printed output, from the same plan. `sync::apply_shown` compares again and writes only the changes that are still the same as on screen, so a shared file that changed meanwhile counts too. Then the dialog asks for a new comparison.
- Apply remembers the commands as shown, like `--apply`. A plan has both the new ones and all of them (`all_commands`), so the dialog can always show those from before. In the terminal that is `--tool claude`.
- A server that was taken out stays in `sync.json`, so its `claude mcp remove` can be shown again. Nothing forgets it.
- **Edit shared files** opens a tab with a shell in `shared/`, as **Open folder** does: Files shows the directory of the tab in front.
- The end-to-end tests set `CODEX_HOME` too now, so that no window test can write into the real `~/.codex`.
- `window.reload()` in the end-to-end tests could go on with the old page, because `window.cliws` can't be taken away. A test of the jump box failed on that once.
