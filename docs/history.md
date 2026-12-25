[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Saved sessions

The AI CLIs save your conversations. `cliws history` lists them in one place, the most recently used first, so you can find one again without remembering where you had it, and `cliws resume` goes on with one. The [desktop window](#in-the-window) and [`cliws tui`](#in-cliws-tui) have the same list under **Resume…**. For now they know **Claude Code's**, **Gemini CLI's** and **GitHub Copilot CLI's**. Those of Copilot are listed, but [can't be resumed](#github-copilot-clis) from here yet. Codex CLI's come next.

```cmd
cliws history                        :: the newest 20
cliws history login test             :: only those with both words
cliws history --project .            :: only this folder on disk (and what is inside it)
cliws history -n 100                 :: more of them
cliws history --tool claude --json   :: for scripts
cliws resume 7d1f                    :: go on with the one whose id starts like that
```

```
claude       7d1f0c52  5m ago  Fix the login test                D:\code\shop
claude:work  b03e9a14  3h ago  /build docs/plan.md               D:\code\shop\api
claude       52c8d7e0  2d ago  why is the start page so slow?    D:\code\docs

3 saved sessions.
```

Each line has the CLI (with a [profile](#profiles) if it belongs to one), the start of the saved session's id, when it was last used, its title, and its folder on disk.

- **The title** is the one the CLI gave it. Without one, it's the first line of your first prompt, and without that, the id.
- **Words** are looked for in the title, your first prompt and the path of the folder on disk. Case and accents don't matter: `da nang` finds "Đà Nẵng".
- **Not listed**: saved sessions without a prompt from you, those of the CLI's own subagents, and runs without a person (`claude -p`, or a program that uses Claude Code). Claude Code's own list leaves those runs out too. Gemini CLI's files don't tell them apart, so its runs without a person (`gemini -p`) are listed. For Copilot CLI's (`copilot -p`) we couldn't check that, so they're listed too.
- **Where it looks**: `~/.claude`, or the folder in `CLAUDE_CONFIG_DIR` if you set that; `~/.gemini`, or `.gemini` in the folder in `GEMINI_CLI_HOME`; `~/.copilot`, or the folder in `COPILOT_HOME`; and the config folder of each of your [profiles](#profiles).
- **Long ones**: only the start and the end of a file are read. When your first prompt is very long, such as one with a big picture in it, the saved session may show its id and not be found by that prompt.
- **How long they're kept** is up to the CLI. Claude Code deletes old ones after 30 days, unless you change `cleanupPeriodDays` in its settings, and so does Gemini CLI (`general.sessionRetention`).

## Going on with one

`cliws resume 7d1f` starts the CLI's own resume (`claude --resume <id>`, `gemini --resume <id>`) in the folder on disk the saved session belongs to, wherever you are now. The CLI gets this terminal to itself, and when it exits, `cliws` exits with the same code.

- **The start of the id** is enough, as `cliws history` shows it. When several start like that, it lists them with their whole ids and starts nothing.
- **It says what's missing**, and starts nothing, when that folder on disk is gone, the CLI isn't on your PATH, or the CLI can't resume that saved session. For Copilot's it always says that it can't resume them yet.
- **One that changed less than a minute ago** may still be running in another terminal, and two at once would write to the same file. So it asks first; only `y` or `yes` goes on. In a script, where nobody can answer, it starts nothing.

## Profiles

A [profile](running-clis.md#profiles) with its own config folder keeps its conversations there. They're in the list too, marked with the profile, such as `claude:work`, and `cliws resume` starts the CLI with that profile: its config folder, args and env vars. Only the start folder is the saved session's own. With `--json`, `profiles` has the names.

- **CLI Workspaces never chooses an account for you.** When several profiles share a config folder, each saved session in it is listed once, with all of them: `claude:home, claude:work`. `cliws resume` then starts nothing. It shows the command for each, and you run the one you mean. It does the same when a profile's config folder is also the one the CLI uses without a profile.
- **For Gemini CLI**, a profile with its own config folder is one with `--env GEMINI_CLI_HOME=<folder>`. Gemini CLI makes its `.gemini` in there.
- **A profile without a config folder** keeps its conversations where the CLI has them anyway. Nothing tells them apart there, so they show no profile and resume without one. To use the profile, run `cliws run -p <profile> -- --resume <id>` with the whole id, which `cliws history --json` shows.
- **The same id twice**, such as after you copied `~/.claude` to start a profile with it: `cliws resume` shows both and starts nothing.

## Gemini CLI's

- **The version**: resuming needs one that takes a saved session's whole id after `--resume`. Version 0.73.0 does, according to its source code; it wasn't tried with others. An older one may only know `latest` and numbers, and then can't find the saved session.
- **Its folders on disk** are shown in lower case on Windows, as Gemini CLI saves them.
- **Without a folder on disk**: Gemini CLI finds a saved session only in the folder it belongs to. When it has no record of that folder anymore, the saved session is listed without one, and resuming says so and starts nothing. In the window and in `cliws tui` it's only under every folder on disk.
- **Not listed**: what its own list (`gemini --list-sessions`) leaves out, such as a conversation you took back completely, and long ones (over 128 KB) that an older version saved in one piece, as `.json`.

## GitHub Copilot CLI's

- **Resuming isn't there yet.** We had no Copilot CLI to check that `copilot --resume <id>` goes on with the right one, so `cliws resume` and **Resume…** say so and start nothing, whether `copilot` is installed or not. Go on with it where you had it: in Copilot CLI or in VS Code.
- **Conversations from VS Code are in the list too**, marked `copilot` like the others. VS Code runs some of its Copilot sessions with the same engine as Copilot CLI, and these are saved in the same folder in the same form. They're your conversations with Copilot, and this list is for finding those again, so it doesn't hide them. Chats that VS Code keeps in a place of its own aren't looked for.
- **Not listed**: those where nothing was said yet, and those Copilot runs by itself after another one has ended.
- **Copilot's database** (`session-store.db`) is never opened. The files of each saved session say enough.

## In the window

**Resume…** is in three places of the [desktop window](desktop-window.md): the menu you get when you click a workspace, the **+** menu (for the tab in front, or the selected workspace), and an empty pane of a split tab. It lists the saved sessions of that folder on disk and what is inside it, the most recently used first.

- **Type** to find one, in the same places as `cliws history`: the title, your first prompt and the path, without regard to case and accents. ↑/↓ choose, Enter or a click resumes, Esc closes.
- **Every folder on disk** (click it, or Tab and then Space) shows all of them, wherever they are.
- **In a pane that ran a CLI**, when you [reopened its tab](desktop-window.md#going-on-with-the-conversation), Resume… comes first and starts with that CLI's saved sessions only. There, the switch shows those of every CLI too.
- **Where it opens**: in a new tab, or in the pane you picked it from. It always runs in the folder on disk it belongs to, and the tab goes under the workspace of that folder if you have one. In a split tab, a pane can run in another folder than the rest; Files and the review panel then still follow the tab.
- **One of a [profile](#profiles)** is marked with it, such as `claude:work`, and goes on with that profile. When several share it, the window starts nothing either: it shows the command for each, to copy into a terminal. A copy with the same id in another profile's config folder is a line of its own here, and goes on with the profile on that line.
- **When it ends, press Enter** to go on with the same conversation, with the same profile. It doesn't start a new one.
- **It asks first** when the saved session changed less than a minute ago, and says what's missing when it can't be resumed, as `cliws resume` does.
- **Saving a tab's layout** saves the CLI and profile of such a pane, not the conversation: opening the layout starts a new one.

## In cliws tui

**Resume…** is at the end of a workspace's menu in [`cliws tui`](tui.md#going-on-with-a-saved-session). It's the same list as in the window, and picking one opens a new tab: in the folder on disk it belongs to, under its workspace, with its profile. **Tab** shows those of every folder on disk. When its program has ended, `r` goes on with the same conversation.

## What it does with the CLIs' files

**It only reads.** The CLIs' files are never changed, moved or locked, and nothing in them is copied into CLI Workspaces' own files. Lines and files it can't read are skipped; with `CLIWS_LOG=debug` the [log](configuration.md) names those files. The very first time can take a few seconds, because Windows checks every file for viruses when it's first opened.
