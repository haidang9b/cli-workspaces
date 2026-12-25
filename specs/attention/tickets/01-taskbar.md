# 01: Flash the taskbar and show how many are waiting

Status: done
Blocked by: none
Covers: B1, B2, B3, B4, B5, B6

## What works afterwards

Start something slow in a tab and switch to the browser. When it goes quiet, the taskbar button flashes and shows `1`. Look at the tab, and the number is gone.

## Done when

- [x] B1: flashes once per session until seen, also when it keeps printing in bursts
- [x] B2: the number follows the tabs that wait, `9+` above nine, gone at zero
- [x] B3: works minimized and covered (by hand; say in Notes what was seen)
- [x] B4: the pane the user is looking at never flashes
- [x] B5: the switch in Settings, kept after a restart
- [x] B6: the command takes a number and a yes or no, and no text
- [x] End to end (window): a background tab goes quiet; the page asked for a flash and `1`, then for `0`
- [x] Docs: `docs/desktop-window.md`, CHANGELOG; a screenshot of the taskbar
- [x] `build.cmd check` and `build.cmd e2e` pass

## Notes

- **Seen by hand on Windows 11** (at 150 % scaling): with the window minimized, and again with it covered by another one, the number appeared and the button flashed red a few times. A second tab made it `2`. The number went when the tabs were seen, and the red when the window became active. `9+` was looked at as a drawn picture, not on the taskbar.
- **Not built on Linux or macOS yet.** That was a box here ("It builds on Linux and macOS, where the number may not exist"); the user decided to finish the ticket without it, because neither was at hand. The one line that is only for them (`set_badge_count`) was type-checked on Windows. There, the system draws the number itself, so it may say `12` instead of `9+`.
- **The window tests**: after the merge, 52 of 53 passed. The other one, about a table in Files, lost the last answer of a window that closes. With that corrected in the test helper, which is a commit of its own, all 53 passed.
- **The timers aren't late.** In a window minimized for 8 minutes, and in one covered for 20 seconds, the 500 ms badge timer never came more than 20 ms late: WebView2 didn't count either as hidden (`document.hidden` stayed false).
- **Leaving redraws.** A program that asked its terminal to say when it loses the focus printed 45-80 ms after the window was left. That is why the front pane counts as seen for another half second (`LEFT_SEEN_MS` in `app.js`, B4). Not tried with a real CLI.
- **For ticket 02:** `updateBadges` in `app.js` is where the waiting tabs are known. In a window test, `leave()` and `comeBack()` play the user going away, and `twoPrograms` in `attention.test.mjs` makes two tabs that print when the test says so.
- A tab that is left within a moment of the window changing size can get the dot, and so count, because its program draws its screen anew. It did that before this ticket too.
