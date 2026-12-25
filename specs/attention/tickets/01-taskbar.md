# 01: Flash the taskbar and show how many are waiting

Status: todo
Blocked by: none
Covers: B1, B2, B3, B4, B5, B6

## What works afterwards

Start something slow in a tab and switch to the browser. When it goes quiet, the taskbar button flashes and shows `1`. Look at the tab, and the number is gone.

## Done when

- [ ] B1: flashes once per session until seen, also when it keeps printing in bursts
- [ ] B2: the number follows the tabs that wait, `9+` above nine, gone at zero
- [ ] B3: works minimized and covered (by hand; say in Notes what was seen)
- [ ] B4: the pane the user is looking at never flashes
- [ ] B5: the switch in Settings, kept after a restart
- [ ] B6: the command takes a number and a yes or no, and no text
- [ ] It builds on Linux and macOS, where the number may not exist
- [ ] End to end (window): a background tab goes quiet; the page asked for a flash and `1`, then for `0`
- [ ] Docs: `docs/desktop-window.md`, CHANGELOG; a screenshot of the taskbar
- [ ] `build.cmd check` and `build.cmd e2e` pass

## Notes

- WebView2 slows timers down in a hidden window. The badge timer in `startTimers` runs there too, but measure how late it gets.
