# 03: Open or copy a web address

Status: done
Blocked by: 02
Covers: B6, B7

## What works afterwards

Ctrl+click on an address shows all of it, with **Open in browser** and **Copy address**.

## Done when

- [x] B6: the menu shows the address that will open, also for a link whose text says something else
- [x] B6: nothing opens on Ctrl+click alone
- [x] B7: the backend refuses anything but `http` and `https` too, and an address can't turn into an option or a second command
- [x] End to end (window): a plain address and an OSC 8 link; the menu; Copy address
- [x] Docs: `docs/desktop-window.md`, `docs/safety.md`, CHANGELOG
- [x] `build.cmd check` passes, and so do the window tests of this ticket and of what it touches. The full `build.cmd e2e` comes with the merge (see Notes)

## Notes

- Opening the browser itself is checked by hand, so that tests don't open pages.

What came out of it:

- **Still to be checked by hand: that the browser really opens.** Everything up to the call that hands the address to Windows has a test (`open_with` in `src/web.rs`); the call itself, `browse`, has none, because it would open a page for whoever runs the tests. To check: print `http://localhost:5173/a?b=1&c=%25`, Ctrl+click it, **Open in browser**, and look whether the browser has the whole address.
- **The window tests that ran**: `output.test.mjs`, `find.test.mjs`, and `workspaces.test.mjs` because of the change in `showMenu`. Not the full `build.cmd e2e`: that is one run on the merged code.
- **No test opens a page**: a window test that offers one calls `catchOpens()` (`desktop/e2e/window.mjs`) first, and asks `opened()` what was picked. It also checks that the backend refuses something that isn't a web address.
- **One way for every address**: what the program wrote goes to `web_address`, through a URL parser and then `WebAddress::new`, and only what comes back is shown, copied and opened. `open_web_address` does the same again and refuses what comes out different.
- **Where an address ends in a line** is a guess, in `web::links`: at a space, a quote, a bracket that was opened before it, or a character no address has; without the punctuation of a sentence at its end. The menu shows what was made of it.
- **A menu ignores the second half of a double click** (`showMenu` in `desktop/ui/dialogs.js`), or Ctrl+double-click could pick what the menu puts under the pointer.
