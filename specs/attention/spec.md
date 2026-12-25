# Attention: notice a waiting session from outside the window

Status: shipped
Milestone: M3.2
Written: 2026-12-25

Agreed on 2026-12-25: the user took the recommended answer to every open question, without an interview.

## Problem

The dot that says a session is waiting is only on tabs and panes. While you work in the browser or the editor, a CLI can wait for minutes before you look.

## What you get

When a session starts waiting and you're in another program, the taskbar button flashes and shows how many tabs are waiting. In the window, one key takes you to the next one, and the sidebar shows which workspace it is in.

## Behaviors

All in the **window**.

- **B1.** When a session starts waiting while the window isn't the active one, its taskbar button flashes. A session does this once until the user has seen it, however often it prints and goes quiet.
- **B2.** The taskbar icon shows how many tabs are waiting (`9+` above nine), and nothing when none is.
- **B3.** It works while the window is minimized or covered.
- **B4.** What the user is looking at never flashes: the focused pane of the front tab, in the active window. Nor does what it prints in the half second after they leave the window.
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
- **Flash and number, no pop-up and no sound.**
- **Shell tabs count too**, by the same rule as the dot, which also shows when a build finishes in a shell.
- **Ctrl+Shift+A** is the key for the next waiting tab. It was free.
- **The next one is the first after the tab in front**, and round again (B7). That tab itself comes last, when one of its other panes waits.
- **Half a second after leaving still counts as seen** (B4, found while building ticket 01). A program can ask its terminal to say when it loses the focus, and then draws its screen anew. Without this, every Alt+Tab away from such a program would flash 2 seconds later. The price: a session that prints its last line in that half second, without ringing the bell, doesn't flash.

## Where it lives

- `desktop/ui/app.js`: `updateBadges` already knows what waits. It marks a tab as seen only while the window has the focus, so B4 follows from it.
- `desktop/ui/attention.js`: when to flash (B1) and which waiting pane is next (B7), given what every session does.
- `desktop/src/api.rs`: one command that takes the number and whether to flash. `desktop/src/taskbar.rs` draws the number. Tauri 2.13 has `request_user_attention` and `set_overlay_icon`, so there is no new dependency. Linux and macOS get `set_badge_count`, with the number as it is.
- The switch lives in the window's localStorage, like the text size, so `config.toml` gets no new key.

## Test seams

| Seam | Covers |
|---|---|
| End to end, window: a background tab goes quiet; what the page asked the taskbar for. The window is minimized meanwhile | B1, B2, B3, B4, B5, B6 |
| Desktop unit tests: the drawn number, `9+` above nine | B2 |
| End to end, window: the key, and the dot in the sidebar | B7, B8 |
| By hand, once: the taskbar itself, and with the window minimized. It belongs to Windows, and a test can't read it | B1, B2, B3 |

## Out of scope

- **Sounds**, notifications with text, and a phone.
- **Knowing for sure that a CLI finished.** That needs hooks in its settings.
- **The TUI**: the terminal it runs in owns the taskbar button.

## Open questions

None.
