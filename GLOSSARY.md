# Glossary

The words CLI Workspaces uses for its own ideas. Use them in specs, tickets, test names, code and docs, and not the ones listed under _Avoid_. Terms get added as they are settled, mostly in `/grill`; the `domain-modeling` skill says how. It holds meanings only: how things work belongs in CLAUDE.md, and what a feature does in its spec.

## Places

**Workspace**:
A named place to work that the user saved: one **directory** with an icon, a color and perhaps a **layout**. Several workspaces can point at the same directory.
_Avoid_: project, bookmark

**Folder**:
A group of **workspaces** in the sidebar, such as `work/clients`. It exists only in CLI Workspaces' config, never on disk.
_Avoid_: group, category

**Directory**:
A folder on disk. Specs and code say "directory" (`dir`) so it can't be mistaken for a **folder**; text shown to users may say "folder on disk" or "path".
_Avoid_: folder, when it could mean either

**Recent folder**:
A **directory** the user opened without saving it as a **workspace**. The name matches the window's sidebar, although it isn't a **folder**.
_Avoid_: unsaved workspace, temporary workspace

## What runs

**Tool**:
One of the AI coding CLIs that CLI Workspaces starts: Claude Code, Copilot CLI, Gemini CLI, Codex CLI. Text shown to users says "CLI".
_Avoid_: agent, assistant, model, provider

**Adapter**:
The description of one **tool**: its command, where it keeps things, its environment variables. It describes the tool and never runs or controls it.
_Avoid_: plugin, driver, integration

**Profile**:
A saved way to start one **tool**: config directory, start directory, arguments and plain environment variables. It may keep two accounts apart, but it isn't an account and holds no login.
_Avoid_: account, credentials

**Launch**:
What a **session** runs: a shell, a **tool**, a tool with a **profile**, or a **saved command**. Written `shell`, `claude`, `claude:work`, `run:dev`.
_Avoid_: command (that's one the user saved), preset

**Saved command**:
A command line that the user saved in one **workspace** under a name, such as `dev` for `npm run dev`. Its **session** ends when the line does. Text shown to users says "command".
_Avoid_: script, task, macro

**Session**:
One real program running in a terminal inside CLI Workspaces, from its start until it exits or is closed. It always comes from a **launch** the user picked or saved.
_Avoid_: process, terminal, conversation

**Saved session**:
A conversation that a **tool** saved to disk and can resume. It isn't a running program: resuming one starts a new **session**.
_Avoid_: session on its own, past session, history entry

**Waiting**:
Said of a **session** whose program probably wants the user: it printed something they haven't seen and then went quiet, or rang the bell. In the window, the same screen drawn again isn't that, and neither is an **aside**. It's a guess from the outside, never read from the conversation.
_Avoid_: idle, finished, done

**Aside**:
A note that a **tool** writes on the screen by itself while the user is away, such as Claude Code's recap. No reason to come back.
_Avoid_: notification, hint

## The interface

**Surface**:
One of the three ways to use CLI Workspaces: the **window**, the **TUI**, or the `cliws` commands. A spec says which ones each behavior is in.
_Avoid_: frontend, client

**Window**:
The desktop app, `cliws-app`.
_Avoid_: GUI, desktop client

**TUI**:
The terminal manager inside a terminal, `cliws tui`.
_Avoid_: console app, text mode

**Tab**:
One entry in the tab bar. In the **window** it holds one to four **panes**; in the **TUI**, exactly one **session**.
_Avoid_: window

**Pane**:
One part of a **tab** in the **window**. It holds one **session**, or is empty until the user picks something to run.
_Avoid_: split, terminal

**Layout**:
A preset arrangement of **panes** (`single`, `columns`, `rows`, `main-side`, `grid`). A **workspace** may save one, with a **launch** for each pane.
_Avoid_: split, template

**Panel**:
The area right of the terminals in the **window**, with the views Files, Changes, History and Worktrees. "Review panel" means its last three, which are about a repository; Files works in any **directory**.
_Avoid_: sidebar (that's the workspace list), drawer

**Document**:
A file open in the **panel**'s Files view. It is shown by a viewer (text, Markdown page, table, image, ...) and may have edits that aren't saved yet.
_Avoid_: tab (that holds **sessions**), buffer

**Page**:
A Markdown **document** shown the way it reads, instead of as text. One **block** of it can be edited at a time.
_Avoid_: preview, WYSIWYG, rich editor

**Block**:
One top-level part of a **page**: a heading, paragraph, list, table, code block. It stands for whole lines of the file.
_Avoid_: node, section

**Action**:
One thing the **window** can do, such as "Split this tab": it has a name, mostly a key, and is found in the jump box after a `>`.
_Avoid_: command (that's a line the user saved in a **workspace**)

**Frame**:
What is around the work in the **window**: title bar, sidebar, tab bar and status bar.
_Avoid_: chrome, shell (that's a program)

## Git

git's own words (branch, commit, stage, stash) mean what git means by them. These need saying:

**Unfinished operation**:
A merge, rebase, cherry-pick or revert that git stopped in the middle of, mostly because of conflicts. It ends by continuing or by aborting, here or in a terminal.
_Avoid_: merge state, merging (it may be a rebase)

**Current**, **incoming**:
The two sides of a conflict: what was checked out, and what is being brought in.
_Avoid_: ours, theirs (git swaps them in a rebase)

**In the way**:
Said of uncommitted changes that checking out a branch would overwrite. Other uncommitted changes simply come along.
_Avoid_: dirty, blocking

## Config sync

**Config sync**:
Writing the **shared files** into each **tool**'s own files. Always both words in text shown to users: "Sync" alone is git's pull and push in the review panel.
_Avoid_: sync on its own, settings sync, import

**Shared files**:
The user's `instructions.md` and `mcp.toml` in CLI Workspaces' config directory: what every **tool** should know, written once.
_Avoid_: source, master copy, template

**Shared part**:
The lines between the two `cliws` markers in a **tool**'s instructions file. **Config sync** owns them; the rest of the file is the user's.
_Avoid_: block (that's a part of a **page**), managed section, region
