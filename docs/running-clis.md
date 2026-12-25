[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Running CLIs and profiles

## cliws run

```cmd
cliws run claude                     :: same as typing `claude`
cliws run claude -w shop             :: ...in the "shop" workspace's folder
cliws run gemini -- --resume latest  :: everything after -- goes to the CLI
cliws run -p work                    :: the profile picks the CLI
cliws run -p work -w shop -- -c      :: profile + workspace + CLI args
```

`cliws run` finds the CLI on your PATH (including npm `.cmd` shims such as `gemini.cmd`), starts it in your current window, and steps aside. Ctrl+C goes to the CLI. When the CLI exits, `cliws` exits with the same code.

A workspace given with `-w` wins over a profile's start folder.

## Profiles

A profile is a saved way to start one CLI: its start folder, a separate config folder, extra args, and plain env vars.

```cmd
cliws profile add work --tool claude --config-dir D:\claude-work --arg --verbose
cliws profile add home --tool gemini --cwd D:\personal --env NODE_OPTIONS=--no-warnings
cliws profile list
cliws profile show work
cliws profile rm home
```

**Separate accounts with `--config-dir`** (Claude Code and Codex only, through their official `CLAUDE_CONFIG_DIR` / `CODEX_HOME`): the profile gets its own config folder, and the first `cliws run -p work` asks you to log in through the CLI's **own** login. CLI Workspaces never sees or stores that login. To give it your shared instructions and MCP servers, run [`cliws sync --profile work`](config-sync.md#profiles). For GitHub Copilot CLI it's refused: it has such a variable (`COPILOT_HOME`), but we couldn't check that its login moves along, and then two profiles that look like two accounts would be the same one.

**Profiles never hold secrets.** These are refused, and nothing is saved:

- env vars whose names look secret: `ANTHROPIC_API_KEY`, `GH_TOKEN`, anything containing `TOKEN`, `SECRET`, `PASSWORD`, `AUTH`, `API_KEY`, `..._KEY`, and so on
- values that look like real keys: `sk-...`, `ghp_...`, `github_pat_...`, `AIza...`
- args such as `--api-key x` or `--token=...`

If you use an API key, set it in your own environment (for example in Windows' environment variables). The CLI inherits it as usual; CLI Workspaces doesn't read or record it.

## doctor

```cmd
cliws doctor          :: readable report
cliws doctor --json   :: for scripts
```

Lists each supported CLI: whether it's on PATH, its version, and whether its settings, MCP config and session folders exist. It only runs `<cli> --version` and checks whether paths exist; it never opens the CLIs' files. Node-based CLIs (Gemini, Copilot) can take 15+ seconds to report a version on a cold start; `cliws doctor` waits up to 30.
