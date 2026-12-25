# 02: Bring back a tab you just closed

Status: done
Blocked by: 01
Covers: B8

## What works afterwards

Close a tab by mistake, press the key, and it is back in its place, with its layout and name.

## Done when

- [x] B8: the last closed tab comes back first, up to ten; the rules for shells and CLIs are those of ticket 01
- [x] With nothing to bring back, the status bar says so
- [x] End to end (window): close a split tab, bring it back
- [x] Docs: the key in `docs/desktop-window.md`, CHANGELOG
- [x] `build.cmd check` and `build.cmd e2e` pass

## Notes

- **Where**: `lasttabs.js` keeps the closed tabs, `{ tab, place }`, the last ten, in memory: `closing(tab, place)` and `reopenClosed()`. Only `closeTab` in `app.js` calls `closing`, so a tab that never got to start anything (`openLayoutTab`) isn't one of them. What comes back is still decided by `returning` in `src/tabs.rs`, and opened by `reopenTabs`.
- **In its place** means right of the nearest tab on its left that is still open. `placeOf(tab)` has the ids of the tabs on its left, and a tab that comes back has its old id, so this also works when several of them were closed. A plain index would be off as soon as one of them can't come back.
- **A tab whose directory is gone** is said, and goes behind the other closed ones: the next press brings back the one before it. It's tried again after them.
- **Ctrl+Shift+Z is redo** in a text field and in a document (`canRedo` in `app.js`); undo and redo on pages and in tables were there first. The terminal never gets the key.
- **Not kept**, as in ticket 01: the sizes of the panes and which one had the focus.
- **For ticket 03**: a closed tab that comes back goes through `reopenTabs` too, so `pane.before` and with it **Resume…** work there without more.
- Tests: "A closed tab" in `desktop/e2e/tabs.test.mjs`. Tabs with empty panes in `state.json` are a quick way to have many tabs: nothing runs in them, so closing asks nothing.
