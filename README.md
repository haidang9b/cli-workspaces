# CLI Workspaces

**Manage the terminals you run AI coding CLIs in.** Claude Code, GitHub Copilot CLI, Gemini CLI, Codex CLI: CLI Workspaces gives them one window with your workspaces on the left, every session as a tab, and the git status in the corner. It saves the folders you work in as named, colored workspaces, starts the real CLIs in the right place with the right settings, and shows you each folder's git repository and branch.

CLI Workspaces **only manages terminals**. It never replaces a CLI, never talks to an AI service, never stores a key or token, and never types into a session for you. See [Safety and privacy](#safety-and-privacy).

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
> cliws ws list
</> cliws       just now  github.com/me/cli-workspaces  main ^1 ~2   D:\code\cli-workspaces
★ api          2h ago    github.com/me/shop (api)      dev clean    D:\code\shop\api
AP review      1d ago    github.com/me/shop            main ?3      D:\code\shop
🧪 scratch      3d ago    -                             (no repo)    C:\Users\me\scratch
```

## Status

| Feature | State |
|---|---|
| `doctor`: find installed CLIs, versions, config and session folders | ✅ ready |
| Workspaces: named folders with icon + color, recent first, repo + branch, optional pane layout | ✅ ready |
| Folders that group workspaces (`work/`, `learning/`, nested), shared by the CLI, the TUI and the window | ✅ ready |
| Open any folder without saving it as a workspace; recently opened folders | ✅ ready |
| Window look: rounded corners, Mica / Acrylic backdrop with adjustable opacity | ✅ ready |
| `run`: start a CLI with a profile and/or in a workspace | ✅ ready |
| Profiles: start folder, separate config folder, args, plain env vars | ✅ ready |
| Desktop window (`cliws-app`, or just `cliws`): workspaces, session tabs, git status, real terminals inside | ✅ ready |
| The same inside a terminal (`cliws tui`) | ✅ ready |
| Session history across CLIs, search, resume | planned |
| Sync instructions and MCP servers to every CLI | planned |

## Install

### Download (Windows 10 and 11)

Each version is on the [Releases page](https://github.com/haidang9b/cli-workspaces/releases) with its notes and two downloads: an installer and a portable zip. You need Windows 11, or Windows 10 version 1809 or later (`winver` shows yours), on x64.

#### Installer (recommended)

1. Download `cliws-<version>-windows-x64-setup.exe` from the latest release and run it. It installs for your account only, so it asks for no admin rights.
2. Keep **Add cliws to my PATH** ticked, so any terminal can run `cliws`.
3. Open **CLI Workspaces** from the Start menu, or run `cliws` in a new terminal window.

It installs into `%LOCALAPPDATA%\Programs\cli-workspaces`. **Update:** run the newer installer; it replaces the old version (close the window first, or let the installer close it). **Uninstall:** Settings > Apps > CLI Workspaces, which also takes it out of your PATH. Your workspaces and profiles stay in `%APPDATA%\cli-workspaces` until you delete that folder.

#### Portable zip

No installer, nothing in Settings > Apps: two programs in a folder.

1. Download `cliws-<version>-windows-x64.zip` from the latest release.
2. Paste this into PowerShell. It unzips the newest download into `%LOCALAPPDATA%\Programs\cli-workspaces` (the installer's folder) and adds that folder to your PATH.
   ```powershell
   $zip = Get-ChildItem "$env:USERPROFILE\Downloads\cliws-*-windows-x64.zip" |
       Sort-Object LastWriteTime | Select-Object -Last 1
   $dir = "$env:LOCALAPPDATA\Programs\cli-workspaces"

   Unblock-File $zip.FullName                                 # no SmartScreen warning
   Expand-Archive $zip.FullName -DestinationPath $dir -Force  # -Force replaces an older version

   # Add the folder to your PATH, the first time only
   $path = [Environment]::GetEnvironmentVariable('Path', 'User')
   if (($path -split ';') -notcontains $dir) {
       [Environment]::SetEnvironmentVariable('Path', ("$path".TrimEnd(';') + ";$dir").TrimStart(';'), 'User')
   }
   ```
3. Open a new terminal, so it sees the new PATH, and check:
   ```powershell
   cliws --version   # e.g. cliws 0.2.0 (39af124)
   cliws doctor      # the AI CLIs it found
   cliws             # opens the window
   ```

Or unzip it by hand and put `cliws.exe` and `cliws-app.exe` together in any folder on your PATH: `cliws` looks for `cliws-app.exe` next to itself.

**Update:** download the new zip and run step 2 again. **Uninstall:** delete `%LOCALAPPDATA%\Programs\cli-workspaces` and take it out of your PATH (Start, then "Edit environment variables for your account"). Your workspaces and profiles stay in `%APPDATA%\cli-workspaces` until you delete that folder too.

#### Either way

- **Not code-signed yet.** Windows SmartScreen may warn before the installer or the first start: choose **More info**, then **Run anyway**. (`Unblock-File` in the zip steps avoids it.)
- **WebView2.** The window runs on the Microsoft Edge WebView2 Runtime. Windows 11 has it, and so do most Windows 10 PCs, since Edge updates install it. The installer tells you if it's missing. Install it with `winget install Microsoft.EdgeWebView2Runtime`. `cliws tui` needs no WebView2.
- **On Windows 10**, Settings offers Acrylic but not Mica, which is Windows 11 only. `cliws ws open` opens a colored tab only inside [Windows Terminal](https://aka.ms/terminal) (`winget install Microsoft.WindowsTerminal`); in other consoles it starts the shell right there.

### Build from source

On Windows you need:

1. **Rust**: `winget install Rustlang.Rustup`
2. **Visual Studio C++ Build Tools** (Rust needs its linker). Run this and click **Yes** on the admin prompt:
   ```cmd
   winget install Microsoft.VisualStudio.2022.BuildTools --override "--passive --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```
3. **git** on PATH, for the repository and branch columns (optional).

Then build both programs, `cliws` (the command) and `cliws-app` (the window), and put them in the same folder on your PATH:

```cmd
git clone https://github.com/haidang9b/cli-workspaces.git
cd cli-workspaces
.\build.cmd release
.\build.cmd app
copy target\release\cliws.exe %USERPROFILE%\.local\bin\
copy target\release\cliws-app.exe %USERPROFILE%\.local\bin\
cliws --version
```

`%USERPROFILE%\.local\bin` is where Claude Code installs itself, so it's usually on PATH already. Any folder on PATH works. `cliws` looks for `cliws-app.exe` next to itself.

`cliws --version` prints the version and the git commit the build came from, such as `cliws 0.2.0 (15a8575)`; `-dirty` means it was built with uncommitted changes. The window shows the same in its title bar. Both programs always share one version; see [CHANGELOG.md](CHANGELOG.md).

The desktop window uses Microsoft Edge WebView2, which comes with Windows 11. The first `.\build.cmd app` takes a few minutes. To pin it to Start, right-click `cliws-app.exe` and choose **Pin to Start**.

## Quick start

```cmd
:: What's installed?
cliws doctor

:: Save the folder you're in as a workspace, with an icon and a color
cd D:\code\shop
cliws ws add shop --icon star --color orange

:: A second workspace on the same folder is fine
cliws ws add shop-review --icon AP --color purple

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

## The desktop window

Run `cliws` with no command (or start `cliws-app.exe` from the Start menu) to open the window. It starts in the folder you ran `cliws` from.

- **Left: your workspaces**, in [folders](#folders) if you made any (folders first, then workspaces, most recently used first), with **+ New workspace** at the top. Click a workspace and pick what to open there: its saved layout, a shell, any installed CLI, or one of your profiles. Double-click opens it right away: its [saved layout](#layouts) if it has one (marked with a small layout icon), otherwise a shell. The **⋯** button (or right-click) edits or removes a workspace. Removing one never touches the folder.
- **Folders** show as a tree in their colors, with how many workspaces each holds. Click one to open or close it. **Drag** a workspace or a folder onto a folder to move it there, or onto empty space to move it to the top level. The folder button next to **Workspaces** makes a new folder (inside the selected one); a folder's **⋯** menu has New workspace here, New folder inside, Edit (rename, move, color) and Remove (what's inside moves up; no workspace is removed).
- **+ New workspace** asks for a name, the folder it goes **in** (the selected one by default), its **path** on disk (type it or click **Browse…**), an icon, a color and a layout, with a live preview. Under **Layout**, pick one of the five layouts and what each pane runs. It saves exactly like `cliws ws add`, with the same checks.
- **Open any folder** without saving it: the open-folder button next to **Workspaces** (or Ctrl+Shift+O) asks for a folder, then what to run there. Folders you opened this way are listed under **Recent folders** at the bottom of the sidebar (and in the **+** menu) until you remove them; their **⋯** menu, or right-clicking such a tab, offers **Save as workspace…** if you want to keep one.
- **Top: one tab per session**, in its workspace's icon and color. A tab is named after its workspace and what its program says it's doing, from the title the program sets for its terminal (as Windows Terminal shows it): `api: ✳ Fix the login test` while Claude Code works on that, `api: cmd - npm test` while cmd runs `npm test`, or `api: claude` until the program sets a title. Paths to programs are shortened to their names (`C:\WINDOWS\system32\cmd.exe` reads `cmd`). **Double-click a tab** (or right-click it, or press Ctrl+Shift+R) to give it a name of your own, such as `dev server`; Enter keeps it, Esc cancels, and an empty name goes back to the automatic one. The tooltip and the title bar still show what the program says. A tab in the background shows **●** when its program went quiet after printing something you haven't seen, or rang the bell. It's probably waiting for you. **…** means it's still printing, and **✕** means its program ended: press Enter in it to start it again (it keeps its name). Middle-click closes a tab.
- **Middle: the session**, a real terminal. Every key goes straight to the program, except the shortcuts below. Pastes arrive as one paste.
- **Split tabs.** The layout button at the right of the tab bar (or Ctrl+Shift+L) splits the active tab into 2, 3 or 4 terminals: 2 side by side, 2 stacked, 1 big + 2, or a 2 × 2 grid. A new pane starts empty and lists what can run there (a shell, a CLI or a profile; press its number). Drag the lines between panes to resize them (double-click one for even sizes), click a pane or press Alt+Arrow to move between them, and use a pane's **×** to end what runs in it. Each pane's header shows what it runs and, dimmer, what its program says it's doing; double-click it (or right-click it) to name the pane. A split tab is named after its focused pane. In a split tab only the pane you're in counts as seen: another pane that goes quiet after new output shows **●** in its header and on the tab. **Save as the layout of …** in the same menu saves the tab's layout and programs to its workspace.
- **Bottom right: git**, like VS Code's status bar: the repository, the branch (with a branch icon), commits to pull and push (`1↓ 2↑`), and changed files (`+` staged, `~` modified, `?` untracked, `!` conflicts, ✓ clean). Hover any of them for details. It follows the active tab's folder and refreshes every 3 seconds.
- **Title bar:** the version, the active tab and its folder in the middle, the settings button, a button to show or hide the workspaces, and minimize / maximize / close. Drag it to move the window and double-click it to maximize. Hover the version to see which git commit the build came from.
- **Settings** (the sliders button, or Ctrl+,): the window **backdrop** (None, **Mica**: your wallpaper blurred, Windows 11; **Acrylic**: what's behind the window, blurred), how opaque the window's background is over it (text always stays solid), and the **default folder color** for folders without one. Changes show as you make them; Cancel puts the old look back. They're saved in `config.toml` under [`[appearance]`](#files-and-settings).

### Keys

| Key | Does |
|---|---|
| Ctrl+Shift+T | New session: pick a folder (the current one or a workspace), then a shell or a CLI |
| Ctrl+Shift+N | New workspace |
| Ctrl+Shift+O | Open a folder without saving it as a workspace |
| Ctrl+, | Settings: backdrop, opacity, default folder color |
| Ctrl+Shift+W | Close the tab, with all its panes (asks first if anything is still running) |
| Ctrl+Shift+B | Show / hide the workspaces |
| Ctrl+Shift+L | Layout of the active tab: split it, even sizes, or save it to the workspace |
| Ctrl+Shift+R | Rename the active tab (empty: the automatic name again) |
| Alt+←/→/↑/↓ | Move to the pane in that direction (split tabs only; otherwise the key goes to the program) |
| Ctrl+Tab, Ctrl+Shift+Tab | Next / previous tab (also Ctrl+PgDn / Ctrl+PgUp) |
| Ctrl+1 … Ctrl+9 | Go to tab 1-9 |
| Ctrl+= / Ctrl+- / Ctrl+0 | Bigger / smaller / normal text |
| Ctrl+C | Copies when text is selected; otherwise goes to the program as usual |
| Ctrl+Shift+C | Copy the selection |
| Ctrl+V, Ctrl+Shift+V | Paste |

Right-click in a terminal also copies the selection. In the workspace list: ↑/↓ choose, Enter opens (a workspace's menu, or a folder), → / ← open / close a folder (← on a workspace goes to its folder), F2 edits, Delete removes.

Closing the window ends the programs in its tabs, so it asks first while any are still running. Claude Code saves conversations as it goes, so `claude --resume` brings one back.

## Inside a terminal: cliws tui

Run `cliws tui` for the same thing inside a terminal, for example over SSH or in VS Code's terminal. CLI Workspaces draws the frame; the middle is the real terminal of the session you're looking at.

- **Left: your workspaces**, in their [folders](#folders) (▾ open, ▸ closed), most recently used first, with **+ New workspace** at the top. Press Enter (or click) on a workspace and pick what to open there: a shell, any installed CLI, or one of your profiles. Enter or a click on a folder opens or closes it; → / ← do too. **+ New workspace** asks for a name, a dir (the current one by default), an icon, a color and a folder; ←/→ browse the built-in icons, colors and existing folders, and a preview shows the result. It saves exactly like `cliws ws add`.
- **Top: one tab per session**, in its workspace's icon and color, named like in the window: the workspace and what the program's own title says (`api: ✳ Fix the login test`, `api: cmd - npm test`), or a name you give it with Ctrl+] then `,`. A tab in the background shows **●** when its program went quiet after printing something you haven't seen, or rang the bell. It's probably waiting for you. **…** means it's still printing, and **✕** means its program ended (press `r` to restart it, `x` to close it).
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
| `,` | Rename the tab: Enter keeps the name, Esc cancels, empty goes back to the automatic name |
| `r` | Restart a tab whose program ended |
| `b` | Show / hide the workspace list |
| `[` | Scroll back through the session's history: ↑↓ PgUp PgDn Home End, any other key returns |
| `?` | Show the keys |
| `q` | Quit (asks first if anything is still running) |
| `Ctrl+]` | Send Ctrl+] itself to the program |

In the workspace list: ↑/↓ choose, Enter open, → / ← open / close a folder (← on a workspace goes to its folder), `a` new workspace, Esc back to the tab, `q` quit.

**Mouse:** click workspaces, **+ New workspace**, tabs and menu items. The wheel scrolls a session's history, or goes to the program if the program uses the mouse. Hold **Shift** while dragging to select text.

Don't like Ctrl+]? Set `prefix` in the [`[tui]` settings](#files-and-settings), for example `"ctrl+q"`.

Quitting CLI Workspaces ends the programs in its tabs. Claude Code saves conversations as it goes, so `claude --resume` brings one back.

## Workspaces

A workspace is a **name for a folder**, plus an icon and a color. Opening a workspace starts a plain shell there, unless you saved a [layout](#layouts) for it yourself. Removing a workspace never touches the folder.

| Command | What it does |
|---|---|
| `cliws ws add <name> [DIR] [--folder F] [--icon I] [--color C] [--layout L] [--pane P]...` | Save a folder on disk. `DIR` defaults to the current one; `--folder work/clients` files it in a [folder](#folders). |
| `cliws ws list [FOLDER]` | All workspaces as a tree of folders, most recently used first, with repository, branch and status. With a folder, just that part. |
| `cliws ws show <name>` | Everything about one: dir, folder, icon, color, layout and panes, repository, repo root, subfolder, branch. |
| `cliws ws set <name> [--dir D] [--folder F \| --no-folder] [--icon I \| --no-icon] [--color C \| --no-color] [--layout L] [--pane P]... [--no-layout]` | Change a workspace. `--folder` moves it to another folder, `--no-folder` to the top level. |
| `cliws ws rename <old> <new>` | Rename. Settings and recent-use history move with it. |
| `cliws ws rm <name>` | Forget it. The folder is not touched. |
| `cliws ws path <name>` | Print the folder, for scripts. |
| `cliws ws open <name> [--here]` | Open a shell in the folder. Inside Windows Terminal you get a new tab titled with the icon and name, colored with the workspace color. `--here`, or any other terminal, runs the shell in the current window; type `exit` to come back. |
| `cliws ws icons` / `cliws ws colors` | Preview the built-in icons and colors. |
| `cliws ws layouts` | List the layouts a workspace can save. |

`ws` is short for `workspace`; both work. Names use letters, digits, `-` and `_`.

**Using it** marks a workspace as recently used: `ws add`, `ws open`, and `run -w`.

### Folders

Folders group workspaces, like folders of bookmarks: `work/` with `api`, `web` and a nested `work/clients/`, `learning/` with `rust-book` and `ml-notes`. They live only in CLI Workspaces' config and have nothing to do with folders on disk: a workspace in `work/` can point anywhere, and moving it between folders never touches files. The CLI, `cliws tui` and the window all show the same tree.

```
> cliws ws list
learning/
  λ rust-book   2h ago  -                    (no repo)   D:\books\rust
  ⚗ ml-notes    3d ago  -                    (no repo)   D:\notes\ml
work/
  clients/
    AP acme     1d ago  github.com/me/acme   main ?3     D:\code\acme
  ★ api         2m ago  github.com/me/shop   dev clean   D:\code\shop\api
>_ dotfiles     5d ago  github.com/me/dots   main clean  C:\Users\me\dotfiles
```

| Command | What it does |
|---|---|
| `cliws folder list` | The folders as a tree, with how many workspaces each holds and their colors. |
| `cliws folder add <path> [--color C]` | Make a folder, such as `work` or `work/clients` (the folders above it too). |
| `cliws folder set <path> --color C \| --no-color` | Change a folder's color. |
| `cliws folder rename <old> <new>` | Rename or move a folder with everything in it: `work/clients` → `clients` or `learning/clients`. |
| `cliws folder rm <path>` | Remove a folder. Its workspaces and folders move up one level; no workspace is removed. |
| `cliws folder default-color [C \| --none]` | Show or set the color of folders that have none of their own. |

`cliws ws add api --folder work/clients` and `cliws ws set api --folder work` make the folder if it doesn't exist yet. Folder names can have spaces and most characters (not `/` or `\`, which separate levels), up to 40 characters, and nest up to 8 deep.

A folder without a color of its own takes its parent folder's, and at the top the default folder color (`cliws folder default-color`, or Settings in the window). Without any, folders use the normal text color.

### Icons and colors

- **Built-in icons** are single-color symbols drawn **in the workspace's color**: `dot ●`, `star ★`, `heart ♥`, `diamond ◆`, `flag ⚑`, `home ⌂`, `gear ⚙`, `cloud ☁`, `check ✔`, `flask ⚗`, `atom ⚛`, `lambda λ`, `code </>`, `term >_`, and more. Run `cliws ws icons` for the full list.
- **Custom icons**: any 1-8 characters. Letters like `--icon AP` are drawn in the workspace color; an emoji like `--icon 🧪` keeps its own colors.
- **Colors**: `red`, `orange`, `yellow`, `green`, `teal`, `cyan`, `blue`, `purple`, `pink`, `gray`, or any `#RRGGBB`. The color is used for the icon and name in `ws list` and for the Windows Terminal tab.

Colors show only when the output goes to a terminal. Set `NO_COLOR=1` to turn them off.

### Layouts

A workspace can save a **layout**: how the desktop window splits its tab, and what each pane runs. Opening that workspace in the window then opens one tab split into those panes, each starting its program. You set this up by hand; CLI Workspaces never picks one for you. A workspace without a layout opens one plain shell.

| Layout | Panes |
|---|---|
| `single` | 1 pane |
| `columns` | 2 side by side |
| `rows` | 2 stacked |
| `main-side` | 3: 1 big on the left, 2 stacked on the right |
| `grid` | 4: 2 × 2 |

A pane runs `shell`, a CLI (`claude`, `copilot`, `gemini`, `codex`), or a CLI with one of your [profiles](#profiles) (`claude:work`). Give one `--pane` per pane, left to right then top to bottom, or none to make every pane a shell:

```cmd
cliws ws add api --layout main-side --pane claude:work --pane shell --pane gemini
cliws ws set api --layout grid                     :: four shells
cliws ws set api --pane claude --pane shell --pane shell --pane codex   :: same layout, new panes
cliws ws set api --no-layout                       :: back to one plain shell
cliws ws layouts                                   :: list the layouts
```

In `config.toml`:

```toml
[workspaces.api]
dir = 'D:\code\api'
layout = "grid"
panes = ["claude:work", "shell", "gemini", "shell"]
```

Layouts are used by the desktop window. `cliws tui` and `cliws ws open` still open one shell. If a pane names a profile you've since removed, only that pane fails to start, with a message saying why; `cliws profile rm` tells you which workspaces use the profile.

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

CLI Workspaces only *reads* git (`git --no-optional-locks status`), so it never locks or changes your repository. If a remote URL contains a user name or token (`https://user:token@github.com/...`), it's removed before anything is shown.

### Jumping to a workspace folder

A program can't change your shell's current folder, so use one of these:

```powershell
# PowerShell
Set-Location (cliws ws path shop)
```

```cmd
:: cmd, typed at the prompt
for /f "delims=" %d in ('cliws ws path shop') do cd /d "%d"

:: cmd, inside a .cmd/.bat file: double the %
for /f "delims=" %%d in ('cliws ws path shop') do cd /d "%%d"
```

Or just `cliws ws open shop`.

## Running CLIs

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

**Separate accounts with `--config-dir`** (Claude Code and Codex only, through their official `CLAUDE_CONFIG_DIR` / `CODEX_HOME`): the profile gets its own config folder, and the first `cliws run -p work` asks you to log in through the CLI's **own** login. CLI Workspaces never sees or stores that login.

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

## Files and settings

| What | Where (Windows) |
|---|---|
| Config: profiles and workspaces | `%APPDATA%\cli-workspaces\config.toml` (`cliws config path` prints it) |
| Recently used workspaces and recently opened folders | `%LOCALAPPDATA%\cli-workspaces\state.json` |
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
shell = "pwsh"       # shell for shell tabs and `ws open --here` (default: %COMSPEC%, i.e. cmd.exe)

[appearance]
folder_color = "gray"  # folders without a color of their own (or a parent's)
backdrop = "acrylic"   # the window's backdrop: "none" (default), "mica" (Windows 11) or "acrylic"
opacity = 75           # the window's background over the backdrop, 20-100 percent (default 80)
```

`prefix` can be Ctrl plus a letter, `space`, or one of `\ ] ^ _`. Keys programs need (Ctrl+C, Ctrl+D, Enter, Tab, Backspace) aren't allowed.

Environment variables:

| Variable | Effect |
|---|---|
| `CLIWS_HOME` | Keep CLI Workspaces' config and data in `<dir>\config` and `<dir>\data` instead. Good for a portable install or for trying things out. The CLIs' own folders are never moved. |
| `CLIWS_LOG` | Log level: `info` (default), `debug`, `trace`, or a filter like `cli_workspaces=debug`. |
| `NO_COLOR` | Any value turns off colored output. |

## Safety and privacy

CLI Workspaces is built so that, to Anthropic, GitHub, Google or OpenAI, it looks exactly like you running their official CLI by hand. Nothing in it could get an account flagged:

- **It wraps, never rewrites.** It starts the real, installed CLIs and passes your keystrokes through untouched. It has no chat of its own.
- **No AI or API traffic.** CLI Workspaces makes no network calls at all.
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

**Ctrl+] does nothing in `cliws tui`.** Some terminals or keyboard layouts don't send it. Pick another key with `prefix` under `[tui]` in `config.toml`. In VS Code's terminal, avoid `ctrl+q`, which VS Code keeps for itself on Windows.

**`cliws tui` says it needs an interactive terminal.** It only runs in a real terminal window, not with its output piped or redirected. Use a subcommand in scripts.

**`cliws` says the window isn't installed.** Copy `cliws-app.exe` into the same folder as `cliws.exe` (see [Install](#install)), or run `cliws tui`.

**Mica looks just like a solid window.** Mica shows your desktop wallpaper, heavily blurred and tinted, so on a dark wallpaper it's subtle. Lower the opacity in Settings, or pick Acrylic, which shows the windows behind.

**A program in a tab looks wrong.** Press Ctrl+] then `b` to give it the full width, and check the log in `%LOCALAPPDATA%\cli-workspaces\logs\` (run with `CLIWS_LOG=debug` for more). As a workaround, `cliws run <tool>` or `cliws ws open` give the program the whole terminal.

**`'build.cmd' is not recognized`.** Some shells (including Claude Code's) set `NoDefaultCurrentDirectoryInExePath`, so call it as `.\build.cmd`.

## Development

```cmd
.\build.cmd               :: debug build
.\build.cmd release       :: optimized build -> target\release\cliws.exe
.\build.cmd run ws list   :: build and run with args
.\build.cmd test [name]   :: tests, optionally filtered by name
.\build.cmd fmt           :: format
.\build.cmd check         :: fmt check + clippy (warnings are errors) + all tests
.\build.cmd dist          :: release build of both programs, zipped, with release notes, in dist\ (no installer)
```

Releases come from git tags. Date the version's section in [CHANGELOG.md](CHANGELOG.md), commit, and push a tag `v<version>`: GitHub Actions ([release.yml](.github/workflows/release.yml)) checks and builds it and makes a draft release with the installer, the zip and that section as its notes. The installer ([cliws-setup.iss](scripts/cliws-setup.iss), Inno Setup) is built only there, so you don't need Inno Setup on your PC. The steps are in [CLAUDE.md](CLAUDE.md) under Versioning.

VS Code is set up in `.vscode/`: rust-analyzer with clippy, build/test tasks through `build.cmd` (Ctrl+Shift+B builds), and an MSVC debugger launch config. Use `CLIWS_HOME` while trying things so your real config stays clean.

Architecture, rules and the roadmap for contributors (and Claude Code) are in [CLAUDE.md](CLAUDE.md).

## License

[MIT](LICENSE).
