[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Config sync

Write your instructions and your MCP servers once, and let CLI Workspaces put them into the files each of your CLIs reads in **every project**.

```cmd
cliws sync --init     :: makes the two files you write them in
cliws sync            :: shows what would change, and writes nothing
cliws sync --apply    :: writes it, after a backup
cliws sync --tool codex --apply     :: only this CLI
cliws sync --profile work --apply   :: only this profile's own config folder
```

1. `cliws sync --init` makes the **shared files** in `%APPDATA%\cli-workspaces\shared\` and prints where they are. One that is there already stays as it is.
2. Write in `instructions.md` what your CLIs should know wherever you work, such as "Answer in simple English" or "Write the test first". Write in `mcp.toml` [which MCP servers](#mcp-servers) they should have.
3. `cliws sync` shows the lines that would be added (`+`) and taken out (`-`):

```
Claude Code: C:\Users\you\.claude\CLAUDE.md
  - Use tabs.
  + Use spaces.

Nothing is written yet. `cliws sync --apply` writes it, after a backup.
```

Run it again whenever you change a shared file. It never runs by itself. If you **empty** one, the next `--apply` takes out what config sync wrote from it before. If you **delete** one, nothing changes: do that if you only want the other half.

For what belongs to **one project**, use that project's own files, such as `CLAUDE.md`, `AGENTS.md` or `.mcp.json`. Config sync leaves those alone.

## Which files

| CLI | Instructions | MCP servers |
|---|---|---|
| Claude Code | `~/.claude/CLAUDE.md` | [commands for you to run](#claude-codes-mcp-servers) |
| GitHub Copilot CLI | `~/.copilot/copilot-instructions.md` | `~/.copilot/mcp-config.json` |
| Gemini CLI | `~/.gemini/GEMINI.md` | `~/.gemini/settings.json` |
| Codex CLI | `~/.codex/AGENTS.md` | `~/.codex/config.toml` |

- **A CLI that isn't installed is skipped.** `--tool <cli>` (`claude`, `copilot`, `gemini`, `codex`) does just that one, also when it isn't installed.
- **If a CLI keeps its files somewhere else** because of its own variable (`CLAUDE_CONFIG_DIR`, `COPILOT_HOME`, `GEMINI_CLI_HOME`, `CODEX_HOME`), its file there is used.
- **Codex CLI** reads `AGENTS.override.md` instead when there is one next to `AGENTS.md`. `cliws sync` tells you.
- For Copilot CLI and Codex CLI this follows their official docs. We haven't been able to try it with the real ones yet.

## Your own text stays

Your instructions go between two lines. That is the **shared part**, and only it is ever changed:

```
<!-- cliws:begin -->
Use spaces.
<!-- cliws:end -->
```

- **Everything around them stays exactly as it is.** Write there what only this CLI should know. You can move the shared part, with its two lines, to another place in the file; it stays where you put it.
- **Change the shared part in `instructions.md`**, not here: the next `--apply` replaces what is between the two lines. `cliws sync` shows that first.
- **A shared file with a key in it, or with one of the two lines, stops everything**, and the message says where.
- **A file that can't be changed safely stays as it is**: when one of the two lines is missing or there twice, when it isn't written in UTF-8, or when it changed since it was compared. `cliws sync` says why, goes on with the other files, and ends with exit code 1.
- **Lines outside the shared part are never shown** by `cliws sync`, because one of them might hold a key. A line inside it that looks like it has a key isn't shown either when it goes away.

## Profiles

A [profile](running-clis.md#profiles) can give its CLI a config folder of its own, such as `D:\claude-work`. `cliws sync` **doesn't touch those**, because instructions for work and for home are often not the same. It says which profiles it left out.

`cliws sync --profile work` does just that one: that CLI, in that folder. The commands for Claude Code's MCP servers then start with `cliws run claude --profile work`, so that they reach the right folder too.

A profile without a config folder of its own reads the same files as the CLI without a profile, so there is nothing to do for it. A folder that doesn't exist yet is refused: start the CLI once with that profile first.

## MCP servers

`mcp.toml` has one table for each server. Its name has only letters, digits and `-`.

```toml
# A program on this computer
[mcp_servers.issues]
command = "npx"
args = ["-y", "@example/issues-mcp"]
env = { LOG_LEVEL = "info" }
env_vars = ["ISSUES_TOKEN"]

# A server at an address
[mcp_servers.docs]
url = "https://mcp.example.com/mcp"
bearer_token_env_var = "DOCS_TOKEN"
env_http_headers = { X-Team = "DOCS_TEAM" }
```

These are the names Codex CLI uses, so an example from its docs often works as it is. Something else in a table, such as a time limit, is refused: put it in that CLI's own file.

**A key stays in your environment.** Write only the **name** of the variable that has it:

- `env_vars`: variables of yours that the program gets.
- `bearer_token_env_var`: the variable with the token for `Authorization: Bearer`.
- `env_http_headers`: other headers, each with the variable that has its value.

Every CLI gets the name in its own way, such as `$ISSUES_TOKEN`, and looks the value up when it starts.

- **Your own servers stay exactly as they are**, and so does everything else in the settings file. Config sync remembers which servers it wrote, and changes or takes out only those.
- **If a server with the same name is there already**, or you changed one of ours there, it stays, and `cliws sync` says so. Take it out in the CLI's file if config sync should write it.
- **A JSON settings file with comments** (`// …`) is left alone, and `cliws sync` says so. Comments in Codex CLI's `config.toml` are fine.
- A `$NAME` in `args`, `env` or `url` is passed on as it is. Some CLIs put the variable's value there, others don't.

### Claude Code's MCP servers

Claude Code keeps them in `~/.claude.json`, next to the state of your account. Config sync **never opens that file**. Instead, `cliws sync` shows the commands of Claude Code's own that do it, and you run them:

```
Claude Code: its MCP servers are in a file that config sync never opens. Run this yourself in PowerShell:
  claude mcp add --scope user --env 'ISSUES_TOKEN=${ISSUES_TOKEN}' --transport stdio issues '--' npx -y '@example/issues-mcp'
```

- On Windows they are for **PowerShell**, not for Command Prompt. On Linux and macOS they are for your usual shell.
- `--apply` remembers that you saw them, so after that only new ones are shown. `cliws sync --tool claude` shows all of them again.
- For a server that changed there is a `claude mcp remove` first. If that server is at an address, Claude Code then also forgets your sign-in there, and `cliws sync` says so.
- Claude Code has the `${NAME}` filled in when it starts a server, so the variable has to be set where you start it.
- A server with a double quote in one of its arguments can't be passed in every PowerShell. `cliws sync` says so; add that one by hand.

## Backups

Before a file changes, it's copied to `%LOCALAPPDATA%\cli-workspaces\backups\<time>\<cli>\`, and `--apply` prints where. The time is in UTC. To go back, copy the file from there. The backups of the last 10 runs are kept. A file that didn't exist before has no backup. If writing stops halfway, for example because the disk is full, the message says where the backup is.

A backup is a full copy. If you had typed a key into that file, it's in the backup as well. Everything stays on your computer.

## No keys

CLI Workspaces never stores a key, so the shared files can't have one: if a line has something that looks like a key, a token or a password, nothing is written, and the message names the line or the server and shows at most 4 characters of it. Write the name of an environment variable instead, such as "the key is in `STAGING_KEY`", or `env_vars` for [a server](#mcp-servers).

It knows the usual ways to write one, such as `ghp_…`, `API_KEY=…`, `password: …` or `https://name:password@…`. It can't know every password, so don't rely on it alone.
