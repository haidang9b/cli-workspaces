# termdock

**Manage the terminals you run AI coding CLIs in.** Claude Code, GitHub Copilot CLI, Gemini CLI, Codex CLI: termdock gives them one window with your workspaces on the left, every session as a tab, and the git status in the corner. It saves the folders you work in as named, colored workspaces, starts the real CLIs in the right place with the right settings, and shows you each folder's git repository and branch.

termdock **only manages terminals**. It never replaces a CLI, never talks to an AI service, never stores a key or token, and never types into a session for you. See [Safety and privacy](#safety-and-privacy).

```
 Workspaces 3              │ 1 ★ api: claude │ 2 ★ api: shell ● │ 3 ✎ docs: gemini … │
 + New workspace           │
›★  api                 2m │  ▐▛███▛█   Claude Code
 ✎  docs                3h │  (the real CLI's screen, exactly as it draws it)
 🧪 scratch             2d │
                           │  ❯ _
 Ctrl+] then: n new · w workspaces · 1-9 tab · x close · ? help    shop (api) main ^1 ~2 ?1
```

```
> termdock ws list
</> termdock    just now  github.com/me/termdock        main ^1 ~2   D:\code\termdock
★ api          2h ago    github.com/me/shop (api)      dev clean    D:\code\shop\api
AP review      1d ago    github.com/me/shop            main ?3      D:\code\shop
🧪 scratch      3d ago    -                             (no repo)    C:\Users\me\scratch
```

## Status

| Feature | State |
|---|---|
| `doctor`: find installed CLIs, versions, config and session folders | ✅ ready |
| Workspaces: named folders with icon + color, recent first, repo + branch, optional pane layout | ✅ ready |
| `run`: start a CLI with a profile and/or in a workspace | ✅ ready |
| Profiles: start folder, separate config folder, args, plain env vars | ✅ ready |
| Desktop window (`termdock-app`, or just `termdock`): workspaces, session tabs, git status, real terminals inside | ✅ ready |
| The same inside a terminal (`termdock tui`) | ✅ ready |
| Session history across CLIs, search, resume | planned |
| Sync instructions and MCP servers to every CLI | planned |

## Install

termdock is built from source. On Windows you need:

1. **Rust**: `winget install Rustlang.Rustup`
2. **Visual Studio C++ Build Tools** (Rust needs its linker). Run this and click **Yes** on the admin prompt:
   ```cmd
   winget install Microsoft.VisualStudio.2022.BuildTools --override "--passive --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```
3. **git** on PATH, for the repository and branch columns (optional).

Then build both programs and put them in the same folder on your PATH:

```cmd
cd D:\Learning\bash-workspace
.\build.cmd release
.\build.cmd app
copy target\release\termdock.exe %USERPROFILE%\.local\bin\
copy target\release\termdock-app.exe %USERPROFILE%\.local\bin\
termdock --version
```

`%USERPROFILE%\.local\bin` is where Claude Code installs itself, so it's usually on PATH already. Any folder on PATH works. `termdock` looks for `termdock-app.exe` next to itself.

`termdock --version` prints the version and the git commit the build came from, such as `termdock 0.2.0 (15a8575)`; `-dirty` means it was built with uncommitted changes. The window shows the same in its title bar. Both programs always share one version; see [CHANGELOG.md](CHANGELOG.md).

The desktop window uses Microsoft Edge WebView2, which comes with Windows 11. The first `.\build.cmd app` takes a few minutes. To pin it to Start, right-click `termdock-app.exe` and choose **Pin to Start**.

## Quick start

```cmd
:: What's installed?
termdock doctor

:: Save the folder you're in as a workspace, with an icon and a color
cd D:\code\shop
termdock ws add shop --icon star --color orange

:: A second workspace on the same folder is fine
termdock ws add shop-review --icon AP --color purple

:: See them all, most recently used first, with repo and branch
termdock ws list

:: Open a plain shell there (a colored tab in Windows Terminal)
termdock ws open shop

:: Start Claude Code in that workspace's folder
termdock run claude -w shop

:: Or do all of it in one window
termdock

:: The same, inside this terminal
termdock tui
```

## The desktop window

Run `termdock` with no command (or start `termdock-app.exe` from the Start menu) to open the window. It starts in the folder you ran `termdock` from.

- **Left: your workspaces**, most recently used first, with **+ New workspace** at the top. Click a workspace and pick what to open there: its saved layout, a shell, any installed CLI, or one of your profiles. Double-click opens it right away: its [saved layout](#layouts) if it has one (marked with a small layout icon), otherwise a shell. The **⋯** button (or right-click) edits or removes a workspace. Removing one never touches the folder.
- **+ New workspace** asks for a name, a folder (type it or click **Browse…**), an icon, a color and a layout, with a live preview. Under **Layout**, pick one of the five layouts and what each pane runs. It saves exactly like `termdock ws add`, with the same checks.
- **Top: one tab per session**, in its workspace's icon and color. A tab in the background shows **●** when its program went quiet after printing something you haven't seen, or rang the bell. It's probably waiting for you. **…** means it's still printing, and **✕** means its program ended: press Enter in it to start it again. Middle-click closes a tab.
- **Middle: the session**, a real terminal. Every key goes straight to the program, except the shortcuts below. Pastes arrive as one paste.
- **Split tabs.** The layout button at the right of the tab bar (or Ctrl+Shift+L) splits the active tab into 2, 3 or 4 terminals: 2 side by side, 2 stacked, 1 big + 2, or a 2 × 2 grid. A new pane starts empty and lists what can run there (a shell, a CLI or a profile; press its number). Drag the lines between panes to resize them (double-click one for even sizes), click a pane or press Alt+Arrow to move between them, and use a pane's **×** to end what runs in it. In a split tab only the pane you're in counts as seen: another pane that goes quiet after new output shows **●** in its header and on the tab. **Save as the layout of …** in the same menu saves the tab's layout and programs to its workspace.
- **Bottom right: git**, like VS Code's status bar: the repository, the branch (with a branch icon), commits to pull and push (`1↓ 2↑`), and changed files (`+` staged, `~` modified, `?` untracked, `!` conflicts, ✓ clean). Hover any of them for details. It follows the active tab's folder and refreshes every 3 seconds.
- **Title bar:** termdock's version, the active tab and its folder in the middle, a button to show or hide the workspaces, and minimize / maximize / close. Drag it to move the window and double-click it to maximize. Hover the version to see which git commit the build came from.

### Keys

| Key | Does |
|---|---|
| Ctrl+Shift+T | New session: pick a folder (the current one or a workspace), then a shell or a CLI |
| Ctrl+Shift+N | New workspace |
| Ctrl+Shift+W | Close the tab, with all its panes (asks first if anything is still running) |
| Ctrl+Shift+B | Show / hide the workspaces |
| Ctrl+Shift+L | Layout of the active tab: split it, even sizes, or save it to the workspace |
| Alt+←/→/↑/↓ | Move to the pane in that direction (split tabs only; otherwise the key goes to the program) |
| Ctrl+Tab, Ctrl+Shift+Tab | Next / previous tab (also Ctrl+PgDn / Ctrl+PgUp) |
| Ctrl+1 … Ctrl+9 | Go to tab 1-9 |
| Ctrl+= / Ctrl+- / Ctrl+0 | Bigger / smaller / normal text |
| Ctrl+C | Copies when text is selected; otherwise goes to the program as usual |
| Ctrl+Shift+C | Copy the selection |
| Ctrl+V, Ctrl+Shift+V | Paste |

Right-click in a terminal also copies the selection. In the workspace list: ↑/↓ choose, Enter opens, F2 edits, Delete removes.

Closing the window ends the programs in its tabs, so it asks first while any are still running. Claude Code saves conversations as it goes, so `claude --resume` brings one back.

## Inside a terminal: termdock tui

Run `termdock tui` for the same thing inside a terminal, for example over SSH or in VS Code's terminal. termdock draws the frame; the middle is the real terminal of the session you're looking at.

- **Left: your workspaces**, most recently used first, with **+ New workspace** at the top. Press Enter (or click) on a workspace and pick what to open there: a shell, any installed CLI, or one of your profiles. **+ New workspace** asks for a name, a folder (the current one by default), an icon and a color; ←/→ browse the built-in icons and colors, and a preview shows the result. It saves exactly like `termdock ws add`.
- **Top: one tab per session**, in its workspace's icon and color. A tab in the background shows **●** when its program went quiet after printing something you haven't seen, or rang the bell. It's probably waiting for you. **…** means it's still printing, and **✕** means its program ended (press `r` to restart it, `x` to close it).
- **Middle: the session.** Every key you press goes straight to the program, except the prefix key. A multi-line paste arrives as one paste, so a long prompt isn't sent line by line. Shift+Enter sends a line feed, which claude, gemini and codex take as "new line".
- **Bottom right: git.** The repository and status of the active tab's folder (or of the selected workspace while you're in the list), refreshed every 3 seconds. The marks are the same as in [Repository and branch](#repository-and-branch).

### Keys

Press **Ctrl+]**, let go, then:

| Key | Does |
|---|---|
| `n` | New session: pick a folder (the current one or a workspace), then a shell or a CLI |
| `w` | Go to the workspace list |
| `a` | New workspace |
| `1`-`9` | Go to tab 1-9 |
| `←` `→` | Previous / next tab |
| `x` | Close the tab (asks first if its program is still running) |
| `r` | Restart a tab whose program ended |
| `b` | Show / hide the workspace list |
| `[` | Scroll back through the session's history: ↑↓ PgUp PgDn Home End, any other key returns |
| `?` | Show the keys |
| `q` | Quit (asks first if anything is still running) |
| `Ctrl+]` | Send Ctrl+] itself to the program |

In the workspace list: ↑/↓ choose, Enter open, `a` new workspace, Esc back to the tab, `q` quit.

**Mouse:** click workspaces, **+ New workspace**, tabs and menu items. The wheel scrolls a session's history, or goes to the program if the program uses the mouse. Hold **Shift** while dragging to select text.

Don't like Ctrl+]? Set `prefix` in the [`[tui]` settings](#files-and-settings), for example `"ctrl+q"`.

Quitting termdock ends the programs in its tabs. Claude Code saves conversations as it goes, so `claude --resume` brings one back.

## Workspaces

A workspace is a **name for a folder**, plus an icon and a color. Opening a workspace starts a plain shell there, unless you saved a [layout](#layouts) for it yourself. Removing a workspace never touches the folder.

| Command | What it does |
|---|---|
| `termdock ws add <name> [FOLDER] [--icon I] [--color C] [--layout L] [--pane P]...` | Save a folder. `FOLDER` defaults to the current one. |
| `termdock ws list` | All workspaces, most recently used first, with repository, branch and status. |
| `termdock ws show <name>` | Everything about one: folder, icon, color, layout and panes, repository, repo root, subfolder, branch. |
| `termdock ws set <name> [--dir D] [--icon I \| --no-icon] [--color C \| --no-color] [--layout L] [--pane P]... [--no-layout]` | Change a workspace. |
| `termdock ws rename <old> <new>` | Rename. Settings and recent-use history move with it. |
| `termdock ws rm <name>` | Forget it. The folder is not touched. |
| `termdock ws path <name>` | Print the folder, for scripts. |
| `termdock ws open <name> [--here]` | Open a shell in the folder. Inside Windows Terminal you get a new tab titled with the icon and name, colored with the workspace color. `--here`, or any other terminal, runs the shell in the current window; type `exit` to come back. |
| `termdock ws icons` / `termdock ws colors` | Preview the built-in icons and colors. |
| `termdock ws layouts` | List the layouts a workspace can save. |

`ws` is short for `workspace`; both work. Names use letters, digits, `-` and `_`.

**Using it** marks a workspace as recently used: `ws add`, `ws open`, and `run -w`.

### Icons and colors

- **Built-in icons** are single-color symbols drawn **in the workspace's color**: `dot ●`, `star ★`, `heart ♥`, `diamond ◆`, `flag ⚑`, `home ⌂`, `gear ⚙`, `cloud ☁`, `check ✔`, `flask ⚗`, `atom ⚛`, `lambda λ`, `code </>`, `term >_`, and more. Run `termdock ws icons` for the full list.
- **Custom icons**: any 1-8 characters. Letters like `--icon AP` are drawn in the workspace color; an emoji like `--icon 🧪` keeps its own colors.
- **Colors**: `red`, `orange`, `yellow`, `green`, `teal`, `cyan`, `blue`, `purple`, `pink`, `gray`, or any `#RRGGBB`. The color is used for the icon and name in `ws list` and for the Windows Terminal tab.

Colors show only when the output goes to a terminal. Set `NO_COLOR=1` to turn them off.

### Layouts

A workspace can save a **layout**: how the desktop window splits its tab, and what each pane runs. Opening that workspace in the window then opens one tab split into those panes, each starting its program. You set this up by hand; termdock never picks one for you. A workspace without a layout opens one plain shell.

| Layout | Panes |
|---|---|
| `single` | 1 pane |
| `columns` | 2 side by side |
| `rows` | 2 stacked |
| `main-side` | 3: 1 big on the left, 2 stacked on the right |
| `grid` | 4: 2 × 2 |

A pane runs `shell`, a CLI (`claude`, `copilot`, `gemini`, `codex`), or a CLI with one of your [profiles](#profiles) (`claude:work`). Give one `--pane` per pane, left to right then top to bottom, or none to make every pane a shell:

```cmd
termdock ws add api --layout main-side --pane claude:work --pane shell --pane gemini
termdock ws set api --layout grid                     :: four shells
termdock ws set api --pane claude --pane shell --pane shell --pane codex   :: same layout, new panes
termdock ws set api --no-layout                       :: back to one plain shell
termdock ws layouts                                   :: list the layouts
```

In `config.toml`:

```toml
[workspaces.api]
dir = 'D:\code\api'
layout = "grid"
panes = ["claude:work", "shell", "gemini", "shell"]
```

Layouts are used by the desktop window. `termdock tui` and `termdock ws open` still open one shell. If a pane names a profile you've since removed, only that pane fails to start, with a message saying why; `termdock profile rm` tells you which workspaces use the profile.

### Repository and branch

For each workspace folder that's inside a git repository, `ws list` and `ws show` show:

- **Repository**: `host/owner/repo` from the `origin` remote (or the first remote), or the repo folder's name if it has no remote. If the workspace is a subfolder of the repo, the subfolder is shown too: `github.com/me/shop (api)`.
- **Branch and status**: `main ^1 v2 +3 ~4 ?5 !1`

  | Mark | Meaning |
  |---|---|
  | `^1` | 1 commit ahead of upstream (to push) |
  | `v2` | 2 commits behind upstream (to pull) |
  | `+3` | 3 staged files |
  | `~4` | 4 modified, unstaged files |
  | `?5` | 5 untracked files or folders |
  | `!1` | 1 file with a merge conflict |
  | `clean` | nothing to commit |

  A detached HEAD shows the commit instead, like `(4f2a9c8)`.

termdock only *reads* git (`git --no-optional-locks status`), so it never locks or changes your repository. If a remote URL contains a user name or token (`https://user:token@github.com/...`), it's removed before anything is shown.

### Jumping to a workspace folder

A program can't change your shell's current folder, so use one of these:

```powershell
# PowerShell
Set-Location (termdock ws path shop)
```

```cmd
:: cmd, typed at the prompt
for /f "delims=" %d in ('termdock ws path shop') do cd /d "%d"

:: cmd, inside a .cmd/.bat file: double the %
for /f "delims=" %%d in ('termdock ws path shop') do cd /d "%%d"
```

Or just `termdock ws open shop`.

## Running CLIs

```cmd
termdock run claude                     :: same as typing `claude`
termdock run claude -w shop             :: ...in the "shop" workspace's folder
termdock run gemini -- --resume latest  :: everything after -- goes to the CLI
termdock run -p work                    :: the profile picks the CLI
termdock run -p work -w shop -- -c      :: profile + workspace + CLI args
```

termdock finds the CLI on your PATH (including npm `.cmd` shims such as `gemini.cmd`), starts it in your current window, and steps aside. Ctrl+C goes to the CLI. When the CLI exits, termdock exits with the same code.

A workspace given with `-w` wins over a profile's start folder.

## Profiles

A profile is a saved way to start one CLI: its start folder, a separate config folder, extra args, and plain env vars.

```cmd
termdock profile add work --tool claude --config-dir D:\claude-work --arg --verbose
termdock profile add home --tool gemini --cwd D:\personal --env NODE_OPTIONS=--no-warnings
termdock profile list
termdock profile show work
termdock profile rm home
```

**Separate accounts with `--config-dir`** (Claude Code and Codex only, through their official `CLAUDE_CONFIG_DIR` / `CODEX_HOME`): the profile gets its own config folder, and the first `termdock run -p work` asks you to log in through the CLI's **own** login. termdock never sees or stores that login.

**Profiles never hold secrets.** These are refused, and nothing is saved:

- env vars whose names look secret: `ANTHROPIC_API_KEY`, `GH_TOKEN`, anything containing `TOKEN`, `SECRET`, `PASSWORD`, `AUTH`, `API_KEY`, `..._KEY`, and so on
- values that look like real keys: `sk-...`, `ghp_...`, `github_pat_...`, `AIza...`
- args such as `--api-key x` or `--token=...`

If you use an API key, set it in your own environment (for example in Windows' environment variables). The CLI inherits it as usual; termdock doesn't read or record it.

## doctor

```cmd
termdock doctor          :: readable report
termdock doctor --json   :: for scripts
```

Lists each supported CLI: whether it's on PATH, its version, and whether its settings, MCP config and session folders exist. It only runs `<cli> --version` and checks whether paths exist; it never opens the CLIs' files. Node-based CLIs (Gemini, Copilot) can take 15+ seconds to report a version on a cold start; termdock waits up to 30.

## Files and settings

| What | Where (Windows) |
|---|---|
| Config: profiles and workspaces | `%APPDATA%\termdock\config.toml` (`termdock config path` prints it) |
| Recently used workspaces | `%LOCALAPPDATA%\termdock\state.json` |
| Logs (7 days kept) | `%LOCALAPPDATA%\termdock\logs\` |

`config.toml` is safe to edit by hand; termdock keeps your comments and layout when it saves:

```toml
[workspaces.shop]
dir = 'D:\code\shop'
icon = "star"        # built-in icon, drawn in orange
color = "orange"

[workspaces.shop-review]
dir = 'D:\code\shop'  # same folder, different workspace
icon = "AP"
color = "#a855f7"

[profiles.work]
tool = "claude"
config_dir = 'D:\claude-work'
args = ["--verbose"]

[tui]
prefix = "ctrl+q"    # key that starts a command in `termdock tui` (default "ctrl+]")
shell = "pwsh"       # shell for shell tabs and `ws open --here` (default: %COMSPEC%, i.e. cmd.exe)
```

`prefix` can be Ctrl plus a letter, `space`, or one of `\ ] ^ _`. Keys programs need (Ctrl+C, Ctrl+D, Enter, Tab, Backspace) aren't allowed.

Environment variables:

| Variable | Effect |
|---|---|
| `TERMDOCK_HOME` | Keep termdock's config and data in `<dir>\config` and `<dir>\data` instead. Good for a portable install or for trying things out. The CLIs' own folders are never moved. |
| `TERMDOCK_LOG` | Log level: `info` (default), `debug`, `trace`, or a filter like `termdock=debug`. |
| `NO_COLOR` | Any value turns off colored output. |

## Safety and privacy

termdock is built so that, to Anthropic, GitHub, Google or OpenAI, it looks exactly like you running their official CLI by hand. Nothing in it could get an account flagged:

- **It wraps, never rewrites.** It starts the real, installed CLIs and passes your keystrokes through untouched. It has no chat of its own.
- **No AI or API traffic.** termdock makes no network calls at all.
- **No credentials.** It never reads, copies or reuses a CLI's login files or tokens. Each CLI logs in by itself.
- **No secrets stored.** No keys, tokens or passwords in config, state, logs or the OS keyring. Profiles refuse them.
- **No automation.** It never types into a session, auto-approves, retries, or switches accounts for you. The only bytes it sends a program on its own are the standard answers every terminal gives when a program asks (cursor position, terminal type). Windows' console needs them to start.
- **Read-only where it matters.** git is only read; the CLIs' config and session files are only checked for existence.
- **Local only.** Everything stays on your machine.

## Troubleshooting

**`doctor` shows "(could not read; it may be slow to start)" for Gemini or Copilot.** That's a cold start. Run `doctor` again.

**No colors.** Colors only appear when output goes straight to a terminal, and not when `NO_COLOR` is set. In the old console host, colors need Windows 10 or newer.

**`ws open` doesn't open a new tab.** New tabs need Windows Terminal (it sets `WT_SESSION`) with `wt.exe` on PATH. Otherwise the shell opens in the current window.

**The repository column shows `-` or `(git not found)`.** The folder isn't in a git repository, or `git` isn't on PATH.

**Ctrl+] does nothing in `termdock tui`.** Some terminals or keyboard layouts don't send it. Pick another key with `prefix` under `[tui]` in `config.toml`. In VS Code's terminal, avoid `ctrl+q`, which VS Code keeps for itself on Windows.

**`termdock tui` says it needs an interactive terminal.** It only runs in a real terminal window, not with its output piped or redirected. Use a subcommand in scripts.

**`termdock` says the window isn't installed.** Copy `termdock-app.exe` into the same folder as `termdock.exe` (see [Install](#install)), or run `termdock tui`.

**A program in a tab looks wrong.** Press Ctrl+] then `b` to give it the full width, and check the log in `%LOCALAPPDATA%\termdock\logs\` (run with `TERMDOCK_LOG=debug` for more). As a workaround, `termdock run <tool>` or `termdock ws open` give the program the whole terminal.

**`'build.cmd' is not recognized`.** Some shells (including Claude Code's) set `NoDefaultCurrentDirectoryInExePath`, so call it as `.\build.cmd`.

## Development

```cmd
.\build.cmd               :: debug build
.\build.cmd release       :: optimized build -> target\release\termdock.exe
.\build.cmd run ws list   :: build and run with args
.\build.cmd test [name]   :: tests, optionally filtered by name
.\build.cmd fmt           :: format
.\build.cmd check         :: fmt check + clippy (warnings are errors) + all tests
```

VS Code is set up in `.vscode/`: rust-analyzer with clippy, build/test tasks through `build.cmd` (Ctrl+Shift+B builds), and an MSVC debugger launch config. Use `TERMDOCK_HOME` while trying things so your real config stays clean.

Architecture, rules and the roadmap for contributors (and Claude Code) are in [CLAUDE.md](CLAUDE.md).
