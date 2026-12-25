# 01: Offer the last tabs on start

Status: done
Blocked by: none
Covers: B1, B2, B3, B4, B5, B6, B9

## What works afterwards

Close the window with tabs open, start it again, click **Reopen N tabs**: they are back, with layouts and names. Shells run; panes that ran a CLI wait for a choice.

## Done when

- [x] B1: order, directory, workspace, layout, launches, own names and the front tab survive a restart, also when the window was killed
- [x] B2: nothing starts before the click; the tabs can be forgotten
- [x] B3: shells start, and a CLI's pane is empty with that CLI first
- [x] B4: `state.json` has no program title in it
- [x] B5: a missing directory and a removed profile are said, and the rest still opens
- [x] B6: opening another tab first doesn't lose the offer
- [x] B9: a broken `state.json` starts an empty window
- [x] End to end (window): two tabs, one split and one renamed; restart; reopen
- [x] Docs: `docs/desktop-window.md`, CHANGELOG; screenshot of the offer
- [x] `build.cmd check` and `build.cmd e2e` pass

## Notes

- Two windows can run at once with the same `state.json`. The spec's Decisions say which one is remembered; the third test in `desktop/e2e/tabs.test.mjs` runs two.
- **What is stored** (`RememberedTab` in `src/tabs.rs`), in `state.json`, in the order of the tab bar. Fields that are empty or false are left out:

  ```json
  "tabs": [
    {
      "dir": "D:\\code\\api", "workspace": "api", "name": "review", "layout": "columns", "front": true,
      "panes": [
        { "launch": { "kind": "tool", "tool": "claude", "profile": "work" }, "name": "reviewer" },
        { "launch": { "kind": "shell" } }
      ]
    }
  ]
  ```

  `launch` is the `Launch` that every command of the window uses. A tab this version can't read is left out, and the rest of the file still counts. Change the file only through `state::update`: it takes turns, because opening a split tab saves several times at once.
- **What isn't stored**: the sizes of the panes and which pane had the focus. The spec doesn't list them; panes come back in even sizes with the first one focused.
- **For ticket 02**: `rememberedTab(tab)` in `desktop/ui/app.js` is one tab in that shape, `api.returningTabs([…])` says what can come back of it, and `reopenTabs` opens it. That puts it at the end and in front; coming back "in its place" needs a position for `addTab`. Closed tabs need no file: they are only kept while the window is open.
- **For ticket 03**: an empty pane that ran a CLI has that launch in `pane.before`, until it's closed by hand. `pickerItems(pane)` puts it first in the list, so **Resume…** goes above it there. `returning` in `src/tabs.rs` decides what waits and what starts.
- The renaming box starts with the automatic name, which can be what a program says. Only a name the user changed is kept, so a title is saved only if somebody edits it into a name themselves.
- Tests: `src/state.rs`, `src/tabs.rs`, `desktop/e2e/tabs.test.mjs`. The stand-in CLI there is `home.stub` in `window.mjs`.
