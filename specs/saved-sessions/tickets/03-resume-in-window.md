# 03: Resume from the window

Status: todo
Blocked by: 02
Covers: B11, B12, B13, B14

## What works afterwards

Click a workspace, pick **Resume…**, type a word of the title and press Enter: the conversation is back in a new tab.

## Done when

- [ ] B12: Resume… in a workspace's menu, the + menu and an empty pane; that directory's first, a switch for all, typing filters
- [ ] B12: with nothing saved there, it says so and still offers the switch
- [ ] B13: opens in a new tab, or in the pane it was picked from, under the right workspace
- [ ] B14: Enter after it ended resumes the same conversation
- [ ] B11: one that may still be running asks first
- [ ] Titles and prompts are set with `textContent`: they are untrusted text
- [ ] End to end (window): a stub CLI and two saved sessions; resume the second one, end it, press Enter
- [ ] Docs: `docs/history.md`, `docs/desktop-window.md`, CHANGELOG, `desktop/ui/README.md`; screenshots of the real window
- [ ] `build.cmd check` and `build.cmd e2e` pass

## Notes

- `pickDialog` in `desktop/ui/prompts.js` takes a promise of its items, so the list can open before the files are read.
- `reopen-tabs/tickets/03` builds on this list.
