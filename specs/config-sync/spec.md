# Config sync: write your instructions and MCP servers once

Status: shipped
Milestone: M4
Written: 2026-12-25, agreed the same day

## Problem

Every CLI reads its own files: `CLAUDE.md`, `GEMINI.md`, `AGENTS.md`, `copilot-instructions.md`, and MCP servers in four formats. To tell all of them the same thing you copy it by hand, and after a while they no longer agree.

## What you get

You keep two files: your instructions, and your MCP servers. `cliws sync` shows what each CLI's own files would get, and `cliws sync --apply` writes it, after a backup. What you wrote in those files yourself stays as it is. The desktop window has the same in a dialog.

It is for the files that count in **all your projects**. Inside a project, `AGENTS.md` already works for Codex CLI, Copilot CLI and Claude Code 2.1.277 or later.

## Behaviors

### The shared files

- **B1.** They are `instructions.md` and `mcp.toml`, in `shared/` in CLI Workspaces' own config directory. `cliws sync --init` makes the ones that aren't there: an empty `instructions.md`, and an `mcp.toml` with an example in comments. It never changes one that is, and prints where they are. With neither there, `cliws sync` says so and names `--init`.
- **B2.** A shared file that is **missing** leaves that half alone everywhere. One that is there but **empty** takes out what config sync wrote before.
- **B3.** A server in `mcp.toml`, `[mcp_servers.<name>]`, has either a `command` (with `args`, `env`, `env_vars`) or a `url` (with `bearer_token_env_var`, `env_http_headers`). Its name has only letters, digits and `-`, doesn't start with `-`, and isn't one that a CLI keeps for itself. Anything else, also an unknown key, is refused with the server and the key named, and nothing is written anywhere.
- **B4.** Anything that looks like a key, token or password, in either file, is refused: nothing is written anywhere, at most 4 characters of it are shown, and the message says to name an environment variable instead.

### What each CLI gets

| | Instructions | MCP servers |
|---|---|---|
| Claude Code | `~/.claude/CLAUDE.md` | commands for the user to run (B9) |
| Copilot CLI | `~/.copilot/copilot-instructions.md` | `~/.copilot/mcp-config.json` |
| Gemini CLI | `~/.gemini/GEMINI.md` | `mcpServers` in `~/.gemini/settings.json` |
| Codex CLI | `~/.codex/AGENTS.md` | `[mcp_servers.<name>]` in `~/.codex/config.toml` |

A CLI's own environment variable for its config directory, such as `CODEX_HOME`, counts here as everywhere else.

- **B5.** The instructions go into the **shared part** of each file, between `<!-- cliws:begin -->` and `<!-- cliws:end -->`. A new shared part goes at the top, so the user's own text comes after it; one that is there already stays where it is. A file that doesn't exist is made. Everything outside the shared part stays byte for byte, also the kind of line endings.
- **B6.** Each MCP server is written the way that CLI wants it. A variable stays a reference (`$NAME`, `${NAME}`, or its name), never its value. Everything else in the file stays byte for byte.
- **B7.** A server with the same name that config sync didn't write, or that was changed since it did, is left as it is, also when it was taken out of `mcp.toml`. The output says so, and that config sync takes over once the user removes it there.
- **B8.** A server taken out of `mcp.toml` is taken out of the CLIs' files too, if it is still as config sync wrote it.
- **B9.** For Claude Code, sync shows the commands that do it: `claude mcp add --scope user ...` for a new server, `claude mcp remove` and then `add` for a changed one, `remove` for one that is gone. The user runs them. They are written for PowerShell on Windows and for a POSIX shell elsewhere, and the output says which. An argument that PowerShell would give to a `.cmd` in a way that cmd reads as something else (`&`, `%` and the like) goes through `cliws run claude --`. When no command can pass an argument whole, the output says that instead, each time. `--apply` remembers which were shown, so later runs show only what changed since; `--tool claude` shows them all again, also those that take out a server. Where a command removes a server at an address, the output says that Claude Code then also forgets its sign-in there.
- **B10.** `~/.claude.json` is never opened, and neither is any CLI's login file.
- **B11.** A file that can't be changed safely is left alone, with the reason but without quoting it: only one of the two markers, or more than one pair; JSON with comments; a comment inside a server of ours in TOML, which would get lost; anything that can't be parsed or isn't UTF-8. The other files still go on, and the exit code is 1.

### `cliws sync`

- **B12.** `cliws sync` shows, for each CLI and file, the lines that would be added and taken out, and writes nothing. A server is one line, whatever it looks like in the file. It shows only what is or was config sync's own. Other lines of those files, which may hold a key, are never shown. Neither is a line of the shared part that goes away and looks like it has a key: the user may have typed it there.
- **B13.** `cliws sync --apply` first copies each file it will change to `backups/<time>/<tool>/` in the data directory, then writes it, and says where the backup is. If the copy fails, that file isn't written. If the writing itself fails, the message says where the copy is. The backups of the last 10 runs are kept.
- **B14.** A file that changed after it was compared isn't written; the output says to run it again. A file that is a link stays one, and what it leads to is changed.
- **B15.** A CLI that isn't installed is skipped, in one line. `--tool <cli>` does only that one, also when it isn't installed.
- **B16.** `--profile <name>` does only that profile's CLI, in that profile's config directory. Without it, no profile's own directory is touched, and the output names those it left out. A profile that has no config directory of its own is refused, with the reason, and so is `--profile` together with `--tool`. So is one whose config directory isn't an absolute path: that would be a project's own in some places. For Claude Code the commands then start with `cliws run claude --profile <name> --`, and all of them are shown each time. The profile's own arguments go along, and the output says so.
- **B17.** When everything is up to date it says so, writes nothing and makes no backup.
- **B18.** If `AGENTS.override.md` is next to Codex CLI's `AGENTS.md`, the output says that Codex reads that one instead.

### Window

- **B19.** **Settings** has **Config sync…**. It opens a dialog with the same comparison, one CLI under the other, and an **Apply** button. Apply writes what is shown and nothing else: if a file or a shared file changed meanwhile, that one isn't written, and the dialog shows the new comparison.
- **B20.** The dialog can switch to a profile that has its own config directory. It starts without one.
- **B21.** Claude Code's commands have a **Copy** button. They are never run or typed for the user. Those shown before are there too, folded up; they are open when they were new in this dialog.
- **B22.** **Edit shared files** makes the missing ones as in B1 and opens `shared/` with Files.

### Everywhere

- **B23.** Config sync runs only when the user asks for it: never on a timer, at start, or when a CLI is started.
- **B24.** The log gets the names of CLIs and numbers, never a line of a file, a command or a variable.

## Hard rules

| Rule | Here |
|---|---|
| Wrap, never rewrite | It writes settings files that the CLIs document for users. It starts no CLI and no MCP server |
| No credentials, no secrets stored or logged | Keys are refused in the shared files (B4), and only names of variables are written (B6). `~/.claude.json` and logins stay closed (B10). **A backup is a full copy**: if the user had typed a key into, say, Gemini's `settings.json`, it is in the backup too. It stays on this computer, only the last 10 runs are kept (B13), and `docs/safety.md` says so |
| Nothing typed into a session | Claude Code's commands are shown, to copy. Nothing runs or types them (B9, B21) |
| No network | None. An address in `mcp.toml` is never visited |
| Tool files: read-only, or backup + merge + dry run | Dry run first (B12), backup (B13), only our own part (B5 to B8). Only the files in the table above |
| Git: a repository changes only on a click, nothing forced | Not affected |

## Decisions

Agreed with the user on 2026-12-25:

- **User-wide files only**, because a project already has `AGENTS.md`.
- **Claude Code's MCP servers through its own command, run by the user.** They live in `~/.claude.json` next to the state of the account, which we never open.
- **Profiles only when named.** Instructions for work and for home often differ.
- **The command first, then the window.** Not in `cliws tui`.

Settled while writing this, from the facts:

- **`claude mcp add`, not `claude mcp add-json`** as first proposed: Windows PowerShell 5.1 drops the quotes inside the JSON, so a pasted command would fail.
- **`mcp.toml` uses Codex CLI's names** (`env_vars`, `bearer_token_env_var`, `env_http_headers`). Of the four formats it's the one that names a variable instead of holding a text that stands for it, so a key has no place to go.
- **No `_` in a server's name**: Gemini CLI's docs say it breaks its rules for tools.
- **The text is copied, not imported.** Claude Code and Gemini CLI can import a file with `@path`, the others can't.
- **What was written is remembered in `sync.json`** in the data directory, server by server, because JSON has no place for a marker. It holds no secret, as B4 refused them. Without that file, every server already there counts as the user's.
- **Copilot CLI and Codex CLI are built from their official docs.** Neither is installed on the computer this is built on, so their rows stay ❓ in CLAUDE.md until someone tries them.

## Where it lives

- `src/sync/`: `shared.rs` reads and checks the two files; `mod.rs` compares and gives a plan of what would change, and applies a plan; `markdown.rs`, `json.rs` and `toml.rs` each change our part of one kind of file and keep the rest; `backup.rs`.
- `src/adapters/`: each CLI's files, how it writes a server, and its reserved names. Claude Code's gives commands instead. Adapters describe; `sync` writes.
- `src/history/places.rs` knows which config directories a CLI and its profiles use. `sync` needs the same, so that part moves to where both reach it.
- `src/cli.rs`: `cliws sync [--init] [--tool T] [--profile P] [--apply]`.
- `desktop/src/sync.rs`, thin commands, and `desktop/ui/sync.js`, the dialog.
- New files: `shared/instructions.md` and `shared/mcp.toml` in the config directory, `sync.json` and `backups/` in the data directory. `config.toml` and `state.json` get no new keys, so an older cliws isn't affected.

## Test seams

| Seam | Covers |
|---|---|
| Core functions: the shared files, and a plan and what it leaves on disk, in a temp home | B1 to B8, B10, B11, B13, B14, B16, B24 |
| Adapter: how each CLI writes a server; Claude Code's commands | B3, B6, B9, B18 |
| End to end, commands: `sync --init`, write both files, `sync`, `--apply`, `sync` again, with stubs for the CLIs | B1, B5, B6, B9, B12, B13, B15, B16, B17 |
| End to end, window: open the dialog from Settings, look, apply, and read the files; a file that changes in between | B19 to B22 |

B23 has no test of its own: nothing but the command and the dialog calls `sync`. `/audit` checks that.

## Out of scope

- **Files inside a project**, such as `.mcp.json`.
- **Skills, slash commands, subagents, hooks, permissions and other settings.** Most have no equal in the other CLIs.
- **Different instructions or servers for one CLI.** What only one should know goes in its own file, outside the shared part.
- **Taking over what is already in a CLI's files** into the shared ones.
- **Undo.** The output says where the backup is.
- **More settings of an MCP server**, such as time limits, a start directory or a choice of its tools, and servers that speak only SSE.
- **Checking that a server works** or that a variable is set. The CLIs do that.

## Open questions

None.
