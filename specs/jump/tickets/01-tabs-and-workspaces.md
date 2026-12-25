# 01: Jump to a tab or a workspace

Status: todo
Blocked by: none
Covers: B1, B2, B3, B4

## What works afterwards

Ctrl+Shift+P, a few letters, Enter: the tab is in front, or the workspace's menu is open.

## Done when

- [ ] B1: opens from a terminal too; Esc gives the keyboard back; no key reaches the session
- [ ] B2: waiting tabs, tabs, workspaces, recent folders, in that order, each by last use
- [ ] B3: finds by each of the fields, ignoring case and accents ("da nang" finds "Đà Nẵng")
- [ ] B4: a tab is shown, a workspace opens its menu, and nothing starts by itself
- [ ] A tab that closes while the box is open disappears from it, and picking never lands on another one
- [ ] End to end (window): all of the above with three tabs
- [ ] Docs: the key in `docs/desktop-window.md`, CHANGELOG, `desktop/ui/README.md`; screenshot
- [ ] `build.cmd check` and `build.cmd e2e` pass

## Notes

- Tabs don't record when they were last used yet; the window has to start keeping that.
- Program titles are untrusted text: `textContent` only.
