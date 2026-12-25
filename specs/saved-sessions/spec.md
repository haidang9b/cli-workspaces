# Saved sessions: find a past conversation and resume it

Status: draft
Milestone: M3
Written: 2026-12-25

Not grilled yet. The behaviors are a proposal, and **Open questions** lists what the user still has to decide, each with a recommended answer. The idea of a list that spans every CLI is also in [Orca](https://github.com/stablyai/orca) (MIT); nothing is copied from it.

## Problem

Every CLI saves its conversations, each in its own place and with its own way back. To go on with one, you have to remember which CLI it was, in which directory, and how that CLI resumes.

## What you get

One list of the conversations your CLIs saved, newest first, with a title, the directory and when it was last used. Pick one, and the CLI it belongs to opens it again in a new tab, in the right directory.

## Behaviors

### Everywhere

- **B1.** A saved session is listed with its CLI, its title, its directory and when it was last used. The title is the one the CLI saved; without one, the first line of the first prompt; without that, its id.
- **B2.** The most recently used comes first.
- **B3.** Saved sessions are found in each CLI's usual place and in the config directory of every profile. One found through a profile shows that profile.
- **B4.** A file that can't be read, or a line in it that isn't understood, is skipped; the rest are still listed. The log names the file, never what is in it.
- **B5.** With 1,000 saved sessions of 5 MB each, the list is there within a second. Only the start and the end of a file are read.
- **B6.** Sessions without a prompt from the user, and those of a CLI's own subagents, aren't listed.
- **B7.** Nothing is written, moved or locked in a CLI's directories, and a CLI's database is never opened.

### `cliws` command

- **B8.** `cliws history [query] [--tool T] [--project DIR] [--limit N] [--json]` prints the newest 20 and how many there are. The query looks in the title, the first prompt and the directory, ignoring case and accents.
- **B9.** `cliws resume <id>` starts the CLI's own resume in the session's directory, with its profile, and exits with the CLI's code. The start of an id is enough when only one matches.
- **B10.** If the directory is gone, the CLI isn't installed, or it can't resume that session, it says which and starts nothing.
- **B11.** A saved session that changed less than a minute ago may still be running somewhere. Resuming it asks first, in the command and in the window.

### Window

- **B12.** **Resume…** in a workspace's menu, in the **+** menu and in an empty pane lists the saved sessions of that directory. Typing filters them, and a switch shows those of every directory.
- **B13.** Picking one opens it in a new tab, or in the empty pane it was picked from. The tab belongs to the workspace of that directory if there is one.
- **B14.** Pressing Enter in a resumed session that ended resumes it again; it doesn't start a new conversation.

### TUI

- **B15.** A workspace's menu has the same **Resume…** list, and picking one opens a tab.

## Hard rules

| Rule | Here |
|---|---|
| Wrap, never rewrite | Resuming starts the real CLI with its own option (`claude --resume <id>`). No conversation is shown beyond its title or first prompt |
| No credentials, no secrets stored or logged | Only session files are read, never a login file. Titles and prompts are shown on screen and never saved or logged |
| Nothing typed into a session | The id is an argument of the program. Nothing is typed |
| No network | None |
| Tool files: read-only, or backup + merge + dry run | Read-only (B7) |
| Git: a repository changes only on a click, nothing forced | Not affected |

## Decisions

- **No index on disk.** On this machine, reading the first and last 64 KB of all 206 Claude Code files (1.1 GB, the largest 170 MB) took 0.05 s, with the files probably in the system's cache.
- **The command is `cliws history`**, as planned in CLAUDE.md, although the things it lists are called saved sessions.

## Where it lives

- `src/adapters/<tool>.rs`: `list_sessions` and `resume_spec`, with everything that is particular to one CLI.
- `src/history/`: the common `SessionMeta`, reading the start and end of a file, order, filter.
- `src/launcher.rs`: a launch that resumes. It isn't one of the launches a layout can save.
- `desktop/src/api.rs` and `desktop/ui/`: a thin command, and the list (`pickDialog` in `prompts.js`).
- No new key in `config.toml` or `state.json`.

## Test seams

| Seam | Covers |
|---|---|
| Adapter, with scrubbed files in `tests/fixtures/<tool>/` | B1, B3, B4, B6, B7 |
| Core functions (`history`) | B2, B4, B5 |
| Launch plan | B9, B10, B14 |
| End to end, commands: list, filter, resume with a stub CLI on PATH that prints its arguments and directory | B8, B9, B10, B11 |
| End to end, window: Resume… on a workspace, pick, the stub shows the id | B11, B12, B13, B14 |
| End to end, TUI: the same | B15 |

## Out of scope

- **Searching inside conversations.** It means reading every file in full; it can come later with an index (`rusqlite`).
- **Showing a conversation, or renaming or deleting one.** That's the CLI's job, and its files are read-only here.
- **Moving a conversation from one CLI to another.** It would need to understand the conversation.

## Open questions

1. **The word.** "Saved session" for a conversation a CLI saved, as GLOSSARY.md uses for now? → Yes: it is already in use and clearly not a running session.
2. **Where in the window?** A list that opens from **Resume…**, or a fifth view in the panel? → The list: it is where you choose what to run, and it's much less to build. CLAUDE.md's plan says "panel", so that line changes.
3. **What shows first?** That directory's, with a switch for all? → Yes.
4. **Runs without a person** (`claude -p`, SDK programs): list them? → Hide them, if the files tell them apart reliably.
5. **A session that may still be running** (B11): ask first? → Yes: two programs would write to one file.
6. **Codex isn't installed here.** Build it from its documentation, or wait? → Wait (ticket 08), so that no unverified fact ships.
