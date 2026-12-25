# 01: Find in a terminal's output

Status: todo
Blocked by: none
Covers: B1, B2

## What works afterwards

Press the key in a terminal, type `error`, and go from one match to the next with Enter.

## Done when

- [ ] B1: matches are marked and counted; next, previous, upper and lower case, Esc
- [ ] B1: each pane of a split tab has its own bar
- [ ] B2: nothing typed there reaches the program; output that comes in meanwhile doesn't close the bar
- [ ] No match and an empty search are shown as such
- [ ] End to end (window): print 500 lines, find one that has scrolled away
- [ ] Docs: the key in `docs/desktop-window.md`, CHANGELOG, the README of `desktop/ui/vendor/xterm`; screenshot
- [ ] `build.cmd check` and `build.cmd e2e` pass

## Notes

- Take the `@xterm/addon-search` release made for xterm.js 6.0.0.
- If the key is Ctrl+Shift+F, `shortcutFor` in `desktop/ui/app.js` and the sidebar's tooltip change too.
- Look at it in a see-through window as well: the marks need contrast there.
