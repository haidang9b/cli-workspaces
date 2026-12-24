[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Troubleshooting

**`doctor` shows "(could not read; it may be slow to start)" for Gemini or Copilot.** That's a cold start. Run `doctor` again.

**No colors.** Colors only appear when output goes straight to a terminal, and not when `NO_COLOR` is set. In the old console host, colors need Windows 10 or newer.

**`ws open` doesn't open a new tab.** New tabs need Windows Terminal (it sets `WT_SESSION`) with `wt.exe` on PATH. Otherwise the shell opens in the current window.

**The repository column shows `-` or `(git not found)`.** The folder isn't in a git repository, or `git` isn't on PATH.

**Push, pull or fetch fails, but works in a terminal.** The window has no terminal to ask for a password in. git must log in without one: through Git Credential Manager (comes with Git for Windows), or an SSH key loaded in `ssh-agent`. Push once from a tab to set that up. The panel shows git's own message, without any credentials in it.

**Ctrl+] does nothing in `cliws tui`.** Some terminals or keyboard layouts don't send it. Pick another key with `prefix` under `[tui]` in `config.toml`. In VS Code's terminal, avoid `ctrl+q`, which VS Code keeps for itself on Windows.

**`cliws tui` says it needs an interactive terminal.** It only runs in a real terminal window, not with its output piped or redirected. Use a subcommand in scripts.

**`cliws` says the window isn't installed.** Copy `cliws-app.exe` into the same folder as `cliws.exe` (see [Install](install.md)), or run `cliws tui`.

**Mica looks just like a solid window.** Mica shows your desktop wallpaper, heavily blurred and tinted, so on a dark wallpaper it's subtle. Lower the opacity in Settings, or pick Acrylic, which shows the windows behind.

**A program in a tab looks wrong.** Press Ctrl+] then `b` to give it the full width, and check the log in `%LOCALAPPDATA%\cli-workspaces\logs\` (run with `CLIWS_LOG=debug` for more). As a workaround, `cliws run <tool>` or `cliws ws open` give the program the whole terminal.

**`'build.cmd' is not recognized`.** Some shells (including Claude Code's) set `NoDefaultCurrentDirectoryInExePath`, so call it as `.\build.cmd`.
