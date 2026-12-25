# 02: Go to the next waiting session

Status: todo
Blocked by: 01
Covers: B7, B8

## What works afterwards

Ctrl+Shift+A goes from one waiting tab to the next, into the right pane. The sidebar shows the dot on the workspace it belongs to.

## Done when

- [ ] B7: goes round the waiting tabs in tab order from the current one, and focuses the waiting pane of a split tab
- [ ] B7: with none waiting, nothing moves and the status bar says so
- [ ] B8: the dot on a workspace, and on a closed folder for what is inside; it goes when the tab was seen
- [ ] The sidebar is updated in place, so no click gets lost
- [ ] End to end (window): two waiting tabs, one of them split; the key twice; the dots
- [ ] Docs: the key in `docs/desktop-window.md`, CHANGELOG
- [ ] `build.cmd check` and `build.cmd e2e` pass

## Notes
