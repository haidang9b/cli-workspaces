# Attention: notice a waiting session from outside the window

Status: draft
Milestone: M3.2
Written: 2026-12-25

Not grilled yet. The behaviors are a proposal, and **Open questions** lists what the user still has to decide, each with a recommended answer.

## Problem

The dot that says a session is waiting is only on tabs and panes. While you work in the browser or the editor, a CLI can wait for minutes before you look.

## What you get

When a session starts waiting and you're in another program, the taskbar button flashes and shows how many tabs are waiting. In the window, one key takes you to the next one, and the sidebar shows which workspace it is in.

## Behaviors

All in the **window**.

- **B1.** When a session starts waiting while the window isn't the active one, its taskbar button flashes. A session does this once until the user has seen it, however often it prints and goes quiet.
- **B2.** The taskbar icon shows how many tabs are waiting (`9+` above nine), and nothing when none is.
- **B3.** It works while the window is minimized or covered.
- **B4.** What the user is looking at never flashes: the focused pane of the front tab, in the active window.
- **B5.** A switch in Settings turns the flashing off. The number stays.
- **B6.** Nothing a session says leaves the window: no title and no text, only the number.
- **B7.** Ctrl+Shift+A goes to the next waiting tab, and to the pane in it. With none, the status bar says so.
- **B8.** A workspace with a waiting tab shows the dot in the sidebar. A closed folder shows it for what is inside.

## Hard rules

| Rule | Here |
|---|---|
| Wrap, never rewrite | Waiting stays a guess from the outside. No hooks are put into a CLI's settings, which is how Orca knows |
| No credentials, no secrets stored or logged | Not affected |
| Nothing typed into a session | Going to a waiting tab only shows it |
| No network | None |
| Tool files: read-only, or backup + merge + dry run | Not touched |
| Git: a repository changes only on a click, nothing forced | Not affected |

## Decisions

- **The taskbar, not Windows notifications.** Those would show a conversation's title on top of other programs, and Windows wants a program registered for them, which the portable zip isn't.

## Where it lives

- `desktop/ui/app.js`: `updateBadges` already knows what waits. It marks a tab as seen only while the window has the focus, so B4 follows from it.
- `desktop/src/api.rs`: one command that takes the number and whether to flash. Tauri 2.13 has `request_user_attention` and `set_overlay_icon`, so there is no new dependency.
- The switch lives in the window's localStorage, like the text size, so `config.toml` gets no new key.

## Test seams

| Seam | Covers |
|---|---|
| End to end, window: a background tab goes quiet; what the page asked the taskbar for | B1, B2, B4, B5, B6 |
| End to end, window: the key, and the dot in the sidebar | B7, B8 |
| By hand, once: the taskbar itself, and with the window minimized. It belongs to Windows, and a test can't read it | B1, B2, B3 |

## Out of scope

- **Sounds**, notifications with text, and a phone.
- **Knowing for sure that a CLI finished.** That needs hooks in its settings.
- **The TUI**: the terminal it runs in owns the taskbar button.

## Open questions

1. **Flash and number, no pop-up and no sound?** → Yes.
2. **Shells too?** The dot also shows when a build finishes in a shell tab. → Yes, the same rule as the dot.
3. **Ctrl+Shift+A** for the next waiting tab? → Yes, it's free.
