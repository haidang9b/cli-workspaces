# 01: Find in a terminal's output

Status: done
Blocked by: none
Covers: B1, B2

## What works afterwards

Press the key in a terminal, type `error`, and go from one match to the next with Enter.

## Done when

- [x] B1: matches are marked and counted; next, previous, upper and lower case, Esc
- [x] B1: each pane of a split tab has its own bar
- [x] B2: nothing typed there reaches the program; output that comes in meanwhile doesn't close the bar
- [x] No match and an empty search are shown as such
- [x] End to end (window): print 500 lines, find one that has scrolled away
- [x] Docs: the key in `docs/desktop-window.md`, CHANGELOG, the README of `desktop/ui/vendor/xterm`; screenshot
- [x] `build.cmd check` passes, and so do the window tests of this ticket and of what it touches. The full `build.cmd e2e` comes with the merge (see Notes)

## Notes

- Take the `@xterm/addon-search` release made for xterm.js 6.0.0.
- If the key is Ctrl+Shift+F, `shortcutFor` in `desktop/ui/app.js` and the sidebar's tooltip change too.
- Look at it in a see-through window as well: the marks need contrast there.

What came out of it:

- **The window tests that ran**: `find.test.mjs`, `output.test.mjs`, `jump.test.mjs`, and in `tabs.test.mjs` the two about closing a tab by mistake and redo in a text field. Not the full `build.cmd e2e`: that is one run on the merged code.
- **The addon doesn't see the terminal itself**, but `SearchedTerminal` in `desktop/ui/findbar.js`. Plainly loaded, it took the user's selection away, and its own marks lay under the bar. Whoever updates the addon checks that it still calls only what is there: `buffer`, `cols`, `rows`, `select`, `clearSelection`, `getSelectionPosition`, `scrollLines`, `registerMarker`, `registerDecoration` and four events.
- **What it costs**: 11 to 57 ms for a search in 10,000 lines (debug build), at most every 250 ms while output comes in, and nothing in a hidden tab.
- **See-through**: looked at with Acrylic at 40 % over a bright picture. The marks have a background and a text color of their own, so they read the same there.
- **`spendKey` in `desktop/ui/dialogs.js`** is for a key that closes something and gives the keyboard back to a terminal: held a moment too long, it would go on to the program. A menu or dialog does it by itself.

For ticket 03 (web addresses): the bar is inside `.terminal-pane`, but not in xterm.js's own element. What listens on the pane has to leave `.find-bar` alone, as its `contextmenu` does. The mark of a match is an element inside `.xterm-screen`, where `OutputLinks` listens, so Ctrl+click should work on one as well. That comes from reading xterm.js, no test clicks there.
