# 01: Offer the last tabs on start

Status: todo
Blocked by: none
Covers: B1, B2, B3, B4, B5, B6, B9

## What works afterwards

Close the window with tabs open, start it again, click **Reopen N tabs**: they are back, with layouts and names. Shells run; panes that ran a CLI wait for a choice.

## Done when

- [ ] B1: order, directory, workspace, layout, launches, own names and the front tab survive a restart, also when the window was killed
- [ ] B2: nothing starts before the click; the tabs can be forgotten
- [ ] B3: shells start, and a CLI's pane is empty with that CLI first
- [ ] B4: `state.json` has no program title in it
- [ ] B5: a missing directory and a removed profile are said, and the rest still opens
- [ ] B6: opening another tab first doesn't lose the offer
- [ ] B9: a broken `state.json` starts an empty window
- [ ] End to end (window): two tabs, one split and one renamed; restart; reopen
- [ ] Docs: `docs/desktop-window.md`, CHANGELOG; screenshot of the offer
- [ ] `build.cmd check` and `build.cmd e2e` pass

## Notes

- To check: can two windows run at once with the same `state.json`? If so, say in the spec which one is remembered.
