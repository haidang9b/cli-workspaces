[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Files and settings

| What | Where (Windows) |
|---|---|
| Config: profiles and workspaces | `%APPDATA%\cli-workspaces\config.toml` (`cliws config path` prints it) |
| Recently used workspaces, recently opened folders, and the window's tabs, to [reopen them](desktop-window.md#reopening-the-tabs-of-last-time) | `%LOCALAPPDATA%\cli-workspaces\state.json` |
| [Config sync](config-sync.md): the instructions and MCP servers you write once | `%APPDATA%\cli-workspaces\shared\` |
| Which MCP servers config sync wrote, or showed commands for | `%LOCALAPPDATA%\cli-workspaces\sync.json` |
| Copies of the files config sync changed (the last 10 runs) | `%LOCALAPPDATA%\cli-workspaces\backups\` |
| Logs (7 days kept) | `%LOCALAPPDATA%\cli-workspaces\logs\` |

`config.toml` is safe to edit by hand; CLI Workspaces keeps your comments and layout when it saves:

```toml
[folders.work]
color = "blue"       # folders inside it are blue too, unless they set their own

[folders."work/clients"]

[workspaces.shop]
dir = 'D:\code\shop'
folder = "work"      # shown inside work/ in the sidebar
icon = "star"        # built-in icon, drawn in orange
color = "orange"

[workspaces.shop.commands]   # started from the workspace's menu
dev = "npm run dev"

[workspaces.shop-review]
dir = 'D:\code\shop'  # same folder, different workspace
icon = "AP"
color = "#a855f7"

[profiles.work]
tool = "claude"
config_dir = 'D:\claude-work'
args = ["--verbose"]

[tui]
prefix = "ctrl+q"    # key that starts a command in `cliws tui` (default "ctrl+]")
shell = "pwsh"       # shell for shell tabs, saved commands and `ws open --here` (default: %COMSPEC%, i.e. cmd.exe)

[appearance]
folder_color = "gray"  # folders without a color of their own (or a parent's)
backdrop = "acrylic"   # the window's backdrop: "none" (default), "mica" (Windows 11) or "acrylic"
opacity = 75           # the window's background over the backdrop, 20-100 percent (default 80)
```

`prefix` can be Ctrl plus a letter, `space`, or one of `\ ] ^ _`. Keys programs need (Ctrl+C, Ctrl+D, Enter, Tab, Backspace) aren't allowed.

Saved [commands](workspaces.md#commands) are new in 0.3.0. Once a workspace has one, 0.2.4 and older can't read the file anymore; remove the commands (`cliws ws set <name> --no-command <command>`) to go back to such a version.

Environment variables:

| Variable | Effect |
|---|---|
| `CLIWS_HOME` | Keep CLI Workspaces' config and data in `<dir>\config` and `<dir>\data` instead. Good for a portable install or for trying things out. The CLIs' own folders are never moved. |
| `CLIWS_LOG` | Log level: `info` (default), `debug`, `trace`, or a filter like `cli_workspaces=debug`. |
| `NO_COLOR` | Any value turns off colored output. |
