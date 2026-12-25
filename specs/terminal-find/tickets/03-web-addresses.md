# 03: Open or copy a web address

Status: todo
Blocked by: 02
Covers: B6, B7

## What works afterwards

Ctrl+click on an address shows all of it, with **Open in browser** and **Copy address**.

## Done when

- [ ] B6: the menu shows the address that will open, also for a link whose text says something else
- [ ] B6: nothing opens on Ctrl+click alone
- [ ] B7: the backend refuses anything but `http` and `https` too, and an address can't turn into an option or a second command
- [ ] End to end (window): a plain address and an OSC 8 link; the menu; Copy address
- [ ] Docs: `docs/desktop-window.md`, `docs/safety.md`, CHANGELOG
- [ ] `build.cmd check` and `build.cmd e2e` pass

## Notes

- Opening the browser itself is checked by hand, so that tests don't open pages.
