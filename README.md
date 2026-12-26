# CLI Workspaces

> One window for every terminal you run an AI coding CLI in.

[![Release](https://img.shields.io/github/v/release/haidang9b/cli-workspaces?label=release)](https://github.com/haidang9b/cli-workspaces/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform: Windows 10 and 11](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078d4.svg)](docs/install.md)
[![Contributions welcome](https://img.shields.io/badge/contributions-welcome-brightgreen.svg)](CONTRIBUTING.md)

**CLI Workspaces** is an open-source terminal manager for AI coding CLIs: Claude Code, GitHub Copilot CLI, Gemini CLI and Codex CLI. It gives them one window with your workspaces on the left, every session as a tab, and the git status in the corner.

It **only manages terminals**. It starts the real, installed CLIs and passes your keys straight through. It never replaces a CLI, never talks to an AI service, never stores a key or token, and never types into a session for you. See [Safety and privacy](docs/safety.md).

## 🤔 Why

Working with AI coding CLIs means a lot of terminals: one per project, per CLI, per account. CLI Workspaces is for when you:

- lose track of **which session is waiting for you** among a dozen tabs,
- keep typing the same `cd` and the same flags to start a CLI **in the right folder with the right settings**,
- use **separate accounts** (work and personal) and want them kept apart,
- want to see each project's **repository and branch** without asking.

## ✨ Features

- 🗂️ **Workspaces**: the folders you work in, saved by name with an icon and a color, grouped in folders (`work/`, `learning/`), most recently used first.
- 🪟 **Every session is a tab**: real terminals in one window. Split a tab into 2-4 panes, and save that layout to a workspace so it opens the same way next time.
- 🔔 **See who's waiting**: a tab shows a dot when its program went quiet after printing something you haven't seen, and is named after what its program says it's doing. While you're in another program, the taskbar button flashes and shows how many are waiting.
- 🚀 **Launcher and profiles**: `cliws run claude -p work -w api` starts a CLI with the right config folder, start folder, args and env vars.
- 📝 **Files next to the terminal**: browse the folder, edit code that saves itself without writing over the AI's changes, and see Markdown, tables, images, PDFs and notebooks as what they are.
- 🔎 **Review what the AI changed**: diffs next to the terminal that refresh as the CLI works, dots on files you haven't looked at, and comments on any line. **Copy review** turns them into one text to paste into your CLI.
- 🌿 **Git built in**: a commit graph and history, stage, commit, push and pull, and **worktrees** so several CLIs can work on one repository without touching each other's files.
- 🕘 **Find a past conversation**: `cliws history` lists the sessions Claude Code, Gemini CLI and GitHub Copilot CLI saved, with title, age and where on disk, and `cliws resume`, or **Resume…** in the window and in `cliws tui`, goes on with one (not Copilot's yet). Codex CLI comes next.
- ⌨️ **In a terminal too**: `cliws tui` is the same layout inside a terminal, for SSH or VS Code's terminal.
- 🩺 **Doctor**: `cliws doctor` lists the CLIs you have installed, their versions and where they keep their files.
- 🌿 **Git without leaving the window**: switch and make branches from the status bar, stash, stage single blocks or lines, merge, rebase, and settle conflicts with a click.
- 🔒 **Safe by design**: no AI or API calls, no credentials read, no secrets stored, nothing typed for you. Only your own git goes online, and only when you click something like Push, Pull or Fetch.

## 🎬 Demo

![The CLI Workspaces window: workspaces in folders on the left with their open tabs under them, four session tabs, the last one split into two terminals, and the git status in the bottom right corner](docs/images/desktop-window.png)

The desktop window: workspaces in their folders on the left, one tab per session (this one split into two panes), and the git status of the active tab's folder in the corner. `cliws tui` gives you the same layout [inside a terminal](docs/tui.md).

Your workspaces from the command line:

```
> cliws ws list
</> cliws       just now  github.com/me/cli-workspaces  main ^1 ~2   D:\code\cli-workspaces
★ api          2h ago    github.com/me/shop (api)      dev clean    D:\code\shop\api
AP review      1d ago    github.com/me/shop            main ?3      D:\code\shop
🧪 scratch      3d ago    -                             (no repo)    C:\Users\me\scratch
```

## 📦 Getting Started

### Installation

On Windows 11, or Windows 10 version 1809 or later (x64):

1. Download `cliws-<version>-windows-x64-setup.exe` from the [latest release](https://github.com/haidang9b/cli-workspaces/releases/latest) and run it. It installs for your account only, so it asks for no admin rights.
2. Keep **Add cliws to my PATH** ticked, so any terminal can run `cliws`.
3. Open **CLI Workspaces** from the Start menu, or run `cliws` in a new terminal window.

The programs aren't code-signed yet, so Windows SmartScreen may warn: choose **More info**, then **Run anyway**.

Prefer a portable zip, or building from source? See the [install guide](docs/install.md).

### Quick Start

```cmd
:: What's installed?
cliws doctor

:: Save the folder you're in as a workspace, with an icon and a color
cd D:\code\shop
cliws ws add shop --icon star --color orange

:: See them all, most recently used first, with repo and branch
cliws ws list

:: Open a plain shell there (a colored tab in Windows Terminal)
cliws ws open shop

:: Start Claude Code in that workspace's folder
cliws run claude -w shop

:: Or do all of it in one window
cliws

:: The same, inside this terminal
cliws tui
```

## 📚 Documentation

| Guide | What's in it |
|---|---|
| [Install](docs/install.md) | The installer, the portable zip, building from source, updating and uninstalling |
| [The desktop window](docs/desktop-window.md) | Sidebar, tabs, split panes, git status, settings and every shortcut |
| [Browsing and editing files](docs/files.md) | The file tree, search, the editor, and pages for Markdown, tables, pictures and more |
| [Reviewing changes](docs/review.md) | Diffs, comments, commits, branches, stash, conflicts, the history graph and worktrees |
| [Inside a terminal: `cliws tui`](docs/tui.md) | The same layout in a terminal, its prefix key and mouse support |
| [Workspaces](docs/workspaces.md) | `cliws ws` and `cliws folder`: folders, icons and colors, layouts, repository and branch |
| [Running CLIs and profiles](docs/running-clis.md) | `cliws run`, `cliws profile` and `cliws doctor` |
| [Saved sessions](docs/history.md) | `cliws history`, `cliws resume` and **Resume…** in the window and in `cliws tui`: find a conversation a CLI saved, and go on with it |
| [Config sync](docs/config-sync.md) | `cliws sync`, or Settings > **Config sync…**: write your instructions and MCP servers once, and see what changes in each CLI's file before it's written |
| [Files and settings](docs/configuration.md) | `config.toml`, where things are stored, environment variables |
| [Safety and privacy](docs/safety.md) | What CLI Workspaces never does, and why |
| [Troubleshooting](docs/troubleshooting.md) | Common problems and their fixes |
| [Changelog](CHANGELOG.md) | What changed in each version |

## 🛠️ Tech Stack

- **Rust**: one core library shared by the CLI, the TUI and the window.
- **[portable-pty](https://crates.io/crates/portable-pty)** (Windows ConPTY) to run the real CLIs in real terminals.
- **[Tauri 2](https://tauri.app)** and **[xterm.js](https://xtermjs.org)** for the desktop window, with plain HTML, CSS and JavaScript (no bundler, no network).
- **[ratatui](https://ratatui.rs)**, **crossterm** and **vt100** for `cliws tui`.
- **clap** for the command line, **toml_edit** so your comments in `config.toml` survive a save.

## 🤝 Contributing

Contributions are welcome: bug reports, fixes, and adapters for more CLIs.

Please read the [Contributing Guide](CONTRIBUTING.md) before opening a pull request. It covers the build, the checks a change must pass, and the two hard rules: CLI Workspaces wraps the real CLIs and never does anything that could put an account at risk.

## 🗺️ Roadmap

- [x] `doctor`: find installed CLIs, their versions, config and session folders
- [x] Launcher and profiles: `cliws run`, `cliws profile`
- [x] Workspaces, folders that group them, and saved pane layouts
- [x] The terminal manager inside a terminal: `cliws tui`
- [x] The desktop window, with split tabs and a Mica / Acrylic backdrop
- [x] Review panel: diffs with comments, commit graph, stage / commit / push, worktrees
- [ ] **Session history**: search past sessions from every CLI and resume one from a single place
- [x] **Config sync**: one shared source for instructions and MCP servers, written out to each CLI's own format

## 💬 Community & Support

- Bug reports and feature requests: [GitHub Issues](https://github.com/haidang9b/cli-workspaces/issues)
- Something not working? Try [Troubleshooting](docs/troubleshooting.md) first, and include the output of `cliws --version` and `cliws doctor` when you report it.

## 📄 License

This project is licensed under the [MIT License](LICENSE).
