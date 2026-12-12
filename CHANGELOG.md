# Changelog

cliws and cliws-app share one version, set once in the root `Cargo.toml`
(`[workspace.package] version`). `cliws --version` and the window's title bar
show it, plus the git commit the build came from (`0.2.0 (15a8575)`, with
`-dirty` when built from uncommitted changes).

Until 1.0, each milestone bumps the minor version (M3 session history will be
0.3.0); fixes in between bump the patch version.

## 0.2.0 (unreleased)

- **New name: CLI Workspaces** (was termdock). The command is `cliws` and the
  window `cliws-app`. Config and data moved to `%APPDATA%\cli-workspaces` and
  `%LOCALAPPDATA%\cli-workspaces`: copy the old `termdock` folders there to
  keep your workspaces and profiles. The env vars are now `CLIWS_HOME`,
  `CLIWS_LOG` and, in started programs, `CLIWS_WORKSPACE`.

- **Desktop window** (`cliws-app`; `cliws` with no command opens it):
  workspaces on the left, sessions as tabs, the real terminals inside
  (xterm.js), dialogs to create, edit and remove workspaces, a VS Code-style
  title bar. The in-terminal version moved to `cliws tui`.
- **Split tabs**: a tab can hold 1-4 terminals in a preset layout (1 pane,
  2 side by side, 2 stacked, 1 big + 2, 2 × 2 grid), with draggable dividers,
  an empty-pane picker, and Alt+Arrow to move between panes.
- **Workspace layouts**: a workspace can save a layout and what each pane runs
  (a shell, a CLI or a profile), set by hand in its dialog, from a tab's
  Layout menu, or with `cliws ws set --layout --pane`. Opening the
  workspace starts those panes. Without a layout it opens a plain shell, as
  before.
- **Git in the status bar** drawn like VS Code: repository and branch icons,
  commits to pull and push, and changed files.
- **Versioning**: one version for both programs, shown in the window; the
  build's git commit in `--version`.

## 0.1.0

- M0-M2: `cliws doctor`, the launcher and profiles (no secrets, ever),
  workspaces with icons, colors and git status, and the terminal manager TUI.
