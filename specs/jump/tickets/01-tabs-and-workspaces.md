# 01: Jump to a tab or a workspace

Status: done
Blocked by: none
Covers: B1, B2, B3, B4

## What works afterwards

Ctrl+Shift+P, a few letters, Enter: the tab is in front, or the workspace's menu is open.

## Done when

- [x] B1: opens from a terminal too; Esc gives the keyboard back; no key reaches the session
- [x] B2: waiting tabs, tabs, workspaces, recent folders, in that order, each by last use
- [x] B3: finds by each of the fields, ignoring case and accents ("da nang" finds "Đà Nẵng")
- [x] B4: a tab is shown, a workspace opens its menu, and nothing starts by itself
- [x] A tab that closes while the box is open disappears from it, and picking never lands on another one
- [x] End to end (window): all of the above with three tabs
- [x] Docs: the key in `docs/desktop-window.md`, CHANGELOG, `desktop/ui/README.md`; screenshot
- [x] `build.cmd check` and `build.cmd e2e` pass

## Notes

- The box is `desktop/ui/jump.js` on top of `pickDialog`, with the sidebar's matching moved to `matching.js` so that both use it. What app.js has to provide is the `host` at the top of `createJump`. Tabs record their last use in `tab.lastUsed`, set in `activateTab`.
- Decided while building: Enter without typing goes to the first waiting tab, else to the tab used before this one. The tab the user is in is listed ("current") but isn't selected first. A directory is found by its last name only, as in the sidebar, or "d" would find everything on D:. The menu opens in the middle of the window, because the sidebar can be hidden.
- The list is made when the box opens and keeps its order; only tabs that close leave it. When the selected one goes, nothing is selected, so Enter picks nothing.
- A key held down when a menu or dialog opens or closes no longer repeats into what comes next (`dialogs.js`, for all of them). Without that, Enter held a moment too long in the box started the first thing in the workspace's menu, or pressed Enter in the program of the tab.
- **For ticket 02**, a file is one more kind of place: `{ id: 'file src/tui/render.rs', heading: 'Files', name: 'render.rs', about: ['src/tui'], icon: 'file', go }`.
  - `find(text)` in `open()` gives the rows at once. Return the files of the last answer after the others, and when `text` is new, start `api.fileFind`. When it answers and the text is still that one, keep the files and call `redraw()`. It asks `find` again with the same text, so remember the text or it searches forever.
  - `redraw()` leaves the rows that stay alone and keeps the selected one, or selects the first when there was none (B6). A file needs no `matches()`: the backend matched its whole path.
  - `host` needs two more: the active tab's directory, and opening a file. `review.show('files')` opens the view, but nothing outside `files.js` can open a document yet.
