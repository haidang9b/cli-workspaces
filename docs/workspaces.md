[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Workspaces

A workspace is a **name for a folder**, plus an icon and a color. Opening a workspace starts a plain shell there, unless you saved a [layout](#layouts) for it yourself. Removing a workspace never touches the folder.

| Command | What it does |
|---|---|
| `cliws ws add <name> [DIR] [--folder F] [--icon I] [--color C] [--layout L] [--pane P]...` | Save a folder on disk. `DIR` defaults to the current one; `--folder work/clients` files it in a [folder](#folders). |
| `cliws ws list [FOLDER]` | All workspaces as a tree of folders, most recently used first, with repository, branch and status. With a folder, just that part. |
| `cliws ws show <name>` | Everything about one: dir, folder, icon, color, layout and panes, saved commands, repository, repo root, subfolder, branch. |
| `cliws ws set <name> [--dir D] [--folder F \| --no-folder] [--icon I \| --no-icon] [--color C \| --no-color] [--layout L] [--pane P]... [--no-layout] [--command N=LINE]... [--no-command N]...` | Change a workspace. `--folder` moves it to another folder, `--no-folder` to the top level. `--command` saves a [command](#commands), `--no-command` removes one. |
| `cliws ws rename <old> <new>` | Rename. Settings and recent-use history move with it. |
| `cliws ws rm <name>` | Forget it. The folder is not touched. |
| `cliws ws path <name>` | Print the folder, for scripts. |
| `cliws ws open <name> [--here]` | Open a shell in the folder. Inside Windows Terminal you get a new tab titled with the icon and name, colored with the workspace color. `--here`, or any other terminal, runs the shell in the current window; type `exit` to come back. |
| `cliws ws icons` / `cliws ws colors` | Preview the built-in icons and colors. |
| `cliws ws layouts` | List the layouts a workspace can save. |

`ws` is short for `workspace`; both work. Names use letters, digits, `-` and `_`.

**Using it** marks a workspace as recently used: `ws add`, `ws open`, and `run -w`.

## Folders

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

## Icons and colors

- **Built-in icons** are single-color symbols drawn **in the workspace's color**: `dot ●`, `star ★`, `heart ♥`, `diamond ◆`, `flag ⚑`, `home ⌂`, `gear ⚙`, `cloud ☁`, `check ✔`, `flask ⚗`, `atom ⚛`, `lambda λ`, `code </>`, `term >_`, and more. Run `cliws ws icons` for the full list.
- **Custom icons**: any 1-8 characters. Letters like `--icon AP` are drawn in the workspace color; an emoji like `--icon 🧪` keeps its own colors.
- **Colors**: `red`, `orange`, `yellow`, `green`, `teal`, `cyan`, `blue`, `purple`, `pink`, `gray`, or any `#RRGGBB`. The color is used for the icon and name in `ws list` and for the Windows Terminal tab.

Colors show only when the output goes to a terminal. Set `NO_COLOR=1` to turn them off.

## Layouts

A workspace can save a **layout**: how the desktop window splits its tab, and what each pane runs. Opening that workspace in the window then opens one tab split into those panes, each starting its program. You set this up by hand; CLI Workspaces never picks one for you. A workspace without a layout opens one plain shell.

| Layout | Panes |
|---|---|
| `single` | 1 pane |
| `columns` | 2 side by side |
| `rows` | 2 stacked |
| `main-side` | 3: 1 big on the left, 2 stacked on the right |
| `grid` | 4: 2 × 2 |

A pane runs `shell`, a CLI (`claude`, `copilot`, `gemini`, `codex`), a CLI with one of your [profiles](running-clis.md#profiles) (`claude:work`), or a [command](#commands) saved in the workspace (`run:dev`). Give one `--pane` per pane, left to right then top to bottom, or none to make every pane a shell:

```cmd
cliws ws add api --layout main-side --pane claude:work --pane shell --pane gemini
cliws ws set api --layout grid                     :: four shells
cliws ws set api --pane claude --pane shell --pane shell --pane codex   :: same layout, new panes
cliws ws set api --command dev="npm run dev" --layout columns --pane claude --pane run:dev   :: the dev server next to Claude Code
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

Layouts are used by the desktop window. `cliws tui` and `cliws ws open` still open one shell. If a pane names a profile you've since removed, only that pane fails to start, with a message saying why; `cliws profile rm` tells you which workspaces use the profile. A command can't be removed while a pane runs it: change the layout first, or in the same call (`--no-layout --no-command dev`).

## Commands

A workspace can save **commands**, such as the dev server and the tests you start in it every day, each with a name of your choice:

```cmd
cliws ws set api --command dev="npm run dev" --command test="npm test -- --watch"
cliws ws set api --command dev="npm start"     :: the same name again changes it
cliws ws set api --no-command test             :: remove one
cliws ws show api                              :: lists them
```

In the desktop window you edit them in [the workspace's dialog](desktop-window.md) (**⋯**, then **Edit…**), under **Commands**. They are in the workspace's menu below the CLIs, in the desktop window and in [`cliws tui`](tui.md). The window also has them in the **+** menu once you've picked the workspace, and in an empty pane's list. A command starts only when you pick it, or open a [layout](#layouts) with a pane that runs it (`--pane run:dev`). It runs in the workspace's folder, through the same shell as a shell tab (`cmd`, unless you set another one in [`config.toml`](configuration.md)), so `&&`, quotes and `%VARIABLES%` work as they do there. When it ends, the tab says so, and **Enter** runs it again (`r` in `cliws tui`).

Two kinds are refused:

- **Secrets.** A command with a token in it, an option such as `--api-key`, or `API_KEY=...`. Set those in your own environment: `%API_KEY%` in a command is fine.
- **The AI CLIs**, such as `claude -p "..."`. Pick a CLI in the menu instead, and keep its options in a [profile](running-clis.md#profiles).

In `config.toml`:

```toml
[workspaces.api.commands]
dev = "npm run dev"
test = "npm test -- --watch"
```

## Repository and branch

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

## Jumping to a workspace folder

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
