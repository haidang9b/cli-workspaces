# 02: Go to the next waiting session

Status: done
Blocked by: 01
Covers: B7, B8

## What works afterwards

Ctrl+Shift+A goes from one waiting tab to the next, into the right pane. The sidebar shows the dot on the workspace it belongs to.

## Done when

- [x] B7: goes round the waiting tabs in tab order from the current one, and focuses the waiting pane of a split tab
- [x] B7: with none waiting, nothing moves and the status bar says so
- [x] B8: the dot on a workspace, and on a closed folder for what is inside; it goes when the tab was seen
- [x] The sidebar is updated in place, so no click gets lost
- [x] End to end (window): two waiting tabs, one of them split; the key twice; the dots
- [x] Docs: the key in `docs/desktop-window.md`, CHANGELOG
- [x] `build.cmd check` passes, and so do the window tests in `attention.test.mjs` and `workspaces.test.mjs`. The full `build.cmd e2e` comes with the merge: see Notes

## Notes

- **Where**: `nextWaiting` in `attention.js` says which pane is next, `goToWaiting` in `app.js` goes there. `paintSidebarBadges` in `app.js` draws the dots, from `updateBadges` in place and from `renderSidebar` after the list was built anew.
- **The dot is the one of the tabs**: an empty `span.tab-badge` in every row of the sidebar, which `paintBadgeSpan` fills. It goes by the tab's workspace, not by its directory, so of two workspaces on one directory only the right one has it.
- **A tab opened from Recent folders has no dot in the sidebar**: it belongs to no workspace, and B8 is about those. Ctrl+Shift+A goes to it like to any other.
- **Two waiting panes in one tab**: the key goes to the first. The other one counts as seen then, because everything in a tab does for 4 seconds after it comes to the front. It was like that with a click on the tab too.
- **A search in the sidebar** can hide the workspace that waits. Its folder shows the dot only when it is closed, as without a search.
- **Checked by breaking it**: with the first waiting tab instead of the next one, and with the list built anew every time, the tests for the order and for the click fail.
- **The full `build.cmd e2e` was not run here**, only `attention.test.mjs` (8 of 8) and `workspaces.test.mjs` (5 of 5): the user asked for less load on the computer, and the full run is done once, on the merged code.
