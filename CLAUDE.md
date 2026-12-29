# CLAUDE.md

Guidance for Claude Code when working in this repository.

## Project

**CLI Workspaces** is a Rust app that makes it easier to manage the terminals I run AI coding CLIs in: Claude Code, GitHub Copilot CLI, Gemini CLI, Codex CLI, and others later. It ships as a CLI (`cliws`, which also has an in-terminal TUI) and a **desktop window** (`cliws-app`, Tauri). It has five features:

1. **Terminal manager** (done), in two forms sharing one core:
   - **Desktop window** (`cliws-app`; `cliws` with no command opens it): workspaces on the left as a tree of folders, each with its open tabs under it, with a **New workspace** button and a search box (Ctrl+Shift+F outside a terminal; in one, that key finds in its output) that filters workspaces, folders and recent folders as you type, sessions as tabs on top (a tab can be split into 2-4 terminals in a preset layout), VS Code-style git status bottom-right, and the real terminals inside (xterm.js), plus dialogs to create, edit and remove workspaces and folders. A dark and a light theme, one box for places and actions (Ctrl+Shift+P, `>` for actions), and a Settings dialog for the theme, the window backdrop (Mica / Acrylic) with an opacity slider and the default folder color. **Open folder** (Ctrl+Shift+O) opens any folder without saving it; such folders show under Recent folders.
   - **TUI** (`cliws tui`): the same layout inside a terminal, for SSH or VS Code's terminal.
   Tabs show which session is waiting for input, and are named after what their program says it's doing (the
   terminal title it sets, OSC 0/2, tidied by `tidy_title` / `tidyTitle`) unless the user renamed the tab or pane.
   **Files** (done, desktop window only; `Ctrl+Shift+E`): the active tab's directory as a tree, and the files opened from it: an editor (Monaco) that saves by itself and never over a change it hasn't seen, and viewers for Markdown (edited block by block), CSV, images, PDF, sound, video, HTML, notebooks and Mermaid. It never runs a file, goes online or writes to a session.
   **Review panel** (done, desktop window only; `Ctrl+Shift+G`): what changed in the active tab's repository, next to the terminal. Three views: **Changes** (staged / unstaged, or the whole branch since a base; diffs; comments on lines; stage, discard, commit, push, pull), **History** (commit graph, one commit's changes) and **Worktrees** (make one as a workspace, with a copy of the files git ignores that `.worktreeinclude` lists; open, remove). It refreshes by itself and marks files that changed since the user looked. **Copy review** puts the comments on the clipboard; the user pastes them. It never sends anything to a session. The branch in the status bar and the panel's **⋯** menu switch, make, merge and rebase branches, stash, tag, and settle conflicts.
2. **Workspaces** (done): named, saved folders with an icon and a color, listed most recently used first, each showing the git repository it belongs to and its branch. Workspaces can be grouped in **folders** (`work/`, `learning/`, nested like `work/clients`): virtual, config-only groups, like bookmark folders, never folders on disk. Each folder may have a color (inherited by the folders inside it, else `[appearance] folder_color`). The CLI (`cliws folder ...`, `ws ... --folder`), the TUI and the window share one tree. Several workspaces can point at the same folder, and they can be renamed. A workspace remembers a folder, and may also save a **layout** of 1-4 panes with what each pane runs (a shell, a CLI, a CLI with a profile, or a saved command), set by the user by hand. Opening a workspace with a layout in the desktop window opens one tab split into those panes, each starting its saved program. With no layout, opening one starts a plain shell there (a colored Windows Terminal tab when possible); `cliws tui` and `ws open` always do that. CLI Workspaces never picks or starts a layout on its own. `cliws run claude -w api` starts a CLI in a workspace's folder.
3. **Launcher + profiles** (done): `cliws run claude --profile work` starts a CLI with the right config folder, start folder, args and plain env vars. Never keys or tokens.
4. **Session history** (in progress: `cliws history` lists Claude Code's, Gemini CLI's and Copilot CLI's; `cliws resume`, or **Resume…** in the desktop window, goes on with one, not with Copilot's yet): list the **saved sessions** of every CLI, search them, and resume one from a single place.
5. **Config sync** (done: `cliws sync`, or **Config sync…** in the window's Settings; not in the TUI): the user's shared files, one for instructions and one for MCP servers, written out to each CLI's own format (CLAUDE.md / GEMINI.md / AGENTS.md, settings.json / config.toml).

### Wrap, never rewrite (hard rule)
CLI Workspaces **manages** the real CLIs. It does **not** re-implement or replace any of them.
- It spawns the real installed binaries (`claude`, `copilot`, `gemini`, `codex`) in real PTYs and passes keystrokes and output through untouched.
- It has no chat UI of its own and never calls a model API (Anthropic, OpenAI, Google, GitHub). There is no prompt handling and no agent loop.
- It does not re-implement a tool's own features: tools, permissions, slash commands, MCP clients, auth/login. If a tool can do it, CLI Workspaces launches the tool to do it.
- It touches tool data only on disk: it reads config and session files, and edits configs only through `sync`, under the rules below.
- If a proposed feature would require understanding or driving a tool's conversation, it is out of scope. Say so instead of building it.

### Account safety: nothing that could get an account banned (hard rule)
CLI Workspaces must look, to every provider, exactly like the user running the official CLI by hand in a normal terminal. Never build any of the following, even if asked casually. If a request needs one of them, refuse and explain why.
- **No credential handling for the tools.** Never read, copy, extract, export, decrypt or reuse a CLI's login tokens or OAuth credentials (for example `~/.claude/.credentials.json`, Copilot/GitHub tokens, anything in the OS keychain that a tool stored). Each CLI logs in by itself, through its own `login` flow.
- **No direct API traffic.** No HTTP calls to Anthropic, OpenAI, Google or GitHub. No proxying, intercepting or rewriting a tool's network traffic. No spoofed user agents or client ids. No using a subscription login outside its own official CLI.
- **No automation of the conversation.** CLI Workspaces never types into a session on its own: no auto-prompting, auto-approve, auto-"continue", scheduled prompts, or keystroke macros sent to a CLI. Only keys the user actually presses get forwarded.
- **No limit evasion.** No rotating or switching accounts or keys to get around rate limits or usage caps, and no automatic retry loops. Profiles exist to keep separate legitimate accounts apart (for example work vs personal), and the user always picks one by hand.
- **No tampering.** Never patch, wrap-inject, hook or modify the CLI binaries or their processes, and never edit their internal state files (credentials, caches, session databases). `sync` may edit only the user-facing config files listed under Rules.
- **No secrets stored, ever.** CLI Workspaces never stores an API key, token, password or cookie: not in config, state, logs, the OS keyring, or anywhere else. Profiles refuse secret-looking env names, token-shaped values and flags such as `--api-key`. If the user has a key in their own environment, child processes inherit it unchanged and CLI Workspaces never reads or records it.
- **Local only.** Session history and logs stay on this machine. Nothing is uploaded or sent anywhere. The one exception is the user's own `git push` / `pull` / `fetch`, run by their git with its own login, each only on their click (never on a timer). That includes sync, adding a remote, and a branch or tag on a remote.

Primary platform: **Windows 11** (PowerShell / Windows Terminal). It must also build and run on Linux and macOS.

Status: M0 (doctor), M1 (launcher + profiles), M1.5 (workspaces), M2 (the TUI), M2.5 (the desktop window), M2.6 (the review panel), M2.7 (Files), M2.8 (git operations) and M4 (config sync) are done. M3, session history, is in progress.

### Why Rust
Chosen for runtime performance in the TUI. It has no GC pauses while relaying PTY output, uses little memory per session, and has mature crates for PTYs (`portable-pty`, from WezTerm, with solid Windows ConPTY support) and terminal emulation (`vt100`). The cost is slower compiles and a steeper learning curve than Go, and we accept it.

## Setup (Windows)

```cmd
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
rustup default stable
rustup component add clippy rustfmt
code --install-extension rust-lang.rust-analyzer
code --install-extension ms-vscode.cpptools
```
The default `x86_64-pc-windows-msvc` toolchain needs **Visual Studio Build Tools** with the C++ (VCTools) workload.

**IDE: VS Code.** Workspace config is in `.vscode/`: rust-analyzer runs clippy on save, tasks call `build.cmd` through `cmd.exe`, and `launch.json` debugs with the MSVC debugger (`cppvsdbg`). The workspace's default terminal is Command Prompt.

## Commands

Builds run from **cmd** (Command Prompt) through `build.cmd`. The commands are the same as raw `cargo` ones:

```cmd
build.cmd                    :: cargo build (debug)
build.cmd release            :: cargo build --release  -> target\release\cliws.exe
build.cmd app                :: desktop window, release -> target\release\cliws-app.exe
build.cmd run doctor         :: cargo run -- doctor   (anything after "run" goes to cliws)
build.cmd run-app            :: build and open the desktop window (debug build, with a console)
build.cmd test               :: cargo test
build.cmd test <name>        :: single test by name substring
build.cmd fmt                :: cargo fmt
build.cmd check              :: fmt --check + clippy -D warnings + test, both crates (run before calling a task done)
build.cmd e2e                :: end-to-end tests in the real window (Node 22+, a few minutes, two windows at a time)
build.cmd eval list          :: the evals of the skills in .claude/skills; how to run them: specs/evals.md
build.cmd dist [-Tag vX.Y.Z] :: release build of both, zip + release notes in dist\ (installer: CI only, see Versioning > Releases)
```

From the Bash tool, call it as `cmd.exe //d //c ".\\build.cmd <args>"`. Claude Code sets `NoDefaultCurrentDirectoryInExePath=1`, so cmd won't run a script from the current folder unless it's written `.\build.cmd`.

A task is done only when `build.cmd check` passes, and `build.cmd e2e` too if `desktop/` changed.

**Every new feature and every bug fix comes with a test that failed before the change.** A feature someone can use also gets
an end-to-end test on each surface it's on. No exceptions for small ones; if something can't be tested, say so and why.

## Spec-driven development

Bigger features are agreed on in writing before they're built. The user types the steps: `/grill` (settle the idea), `/spec`,
`/tickets`, `/build <ticket>` (test-first, one ticket per session), then `/retro`; `/next` shows where things stand. `/audit`
checks a diff against these rules and its spec. Small changes don't need the steps: use the `tdd` skill, `e2e` for end-to-end
tests, `investigate` for a bug whose cause isn't known (`diagnosing-bugs` when it's hard to reproduce), and `fix` for a bug (it writes the
failing test first). For the shape of a module use `codebase-design`, for words and decisions `domain-modeling`; the user types
`/improve-codebase-architecture` to look for what to reshape. When to use the flow, and what each status means: `specs/README.md`.

- Before changing something a spec covers, read `specs/<feature>/spec.md`. Don't build one that isn't `agreed`.
- Use the words in `GLOSSARY.md`. Above all, a **folder** is a sidebar group and a **directory** is on disk.
- Where tests go and how to run them: `specs/test-seams.md`. Changed a skill? Run its eval (`specs/evals.md`). Why something surprising is the way it is: `specs/decisions/`
  (made with the first decision).

## CLI surface

```
# done
cliws doctor [--json]                 # installed CLIs, versions, config + session paths
cliws run [tool] [-p PROFILE] [-w WORKSPACE] [-- <args passed to the tool>]
cliws profile list | show <n> | add <n> --tool T [--cwd] [--config-dir] [--env K=V] [--arg A] [--force] | rm <n>
cliws ws list [FOLDER] | show <n> | icons | colors | layouts
cliws ws add <n> [DIR] [--folder F] [--icon I] [--color C] [--layout L] [--pane P]...
cliws ws set <n> [--dir] [--folder F|--no-folder] [--icon|--no-icon] [--color|--no-color] [--layout L] [--pane P]... [--no-layout]
             [--command NAME=LINE]... [--no-command NAME]...   # saved commands
#   L: single | columns | rows | main-side | grid;  P: shell | <tool> | <tool>:<profile> | run:<command>, one per pane
cliws ws rename <old> <new> | rm <n> | path <n> | open <n> [--here]
cliws folder list | add <path> [--color C] | set <path> --color C|--no-color | rename <old> <new> | rm <path>
cliws folder default-color [C|--none]       # color of folders without one of their own
cliws config path
cliws tui                             # the terminal manager inside this terminal
cliws                                 # (no command) opens the desktop window, cliws-app
cliws history [words]... [--tool T] [--project DIR] [-n N] [--json]   # saved sessions; all but Codex CLI's so far
cliws resume <id>                     # the CLI's own resume, in the saved session's directory, with its profile; the start of an id is enough
cliws sync [--init] [--tool T | --profile P] [--apply]   # config sync: the shared instructions and MCP servers into each CLI's own files. Shows the changes, writes only with --apply
```

## Architecture

A Cargo workspace with two crates:
- the root crate `cli-workspaces`: the core library (`cli_workspaces`, everything below in `src/`) plus
  the CLI/TUI binary `cliws`;
- `desktop/` (crate `cli-workspaces-app`, binary `cliws-app`): the Tauri 2 window. It depends on the core library and adds only the window
  glue, so the CLI never pulls in the GUI stack. The desktop binary is a separate exe because it uses the
  Windows GUI subsystem (no console window) and the CLI must stay a console program.

```
src/
  main.rs        # parse args, set up logging, dispatch, exit with the child's code. Keep thin.
  lib.rs         # module list; everything below is a library so tests can reach it
  clipboard.rs   # the files on the clipboard, shared with File Explorer on Windows: put there and read only when the user
                 #   copies or pastes in Files. Tests use a stand-in, never the user's
  web.rs         # web addresses in a program's output: where they are in a line, what the user is shown of one, and
                 #   handing one they picked to their browser. Only http and https; no address is logged
  version.rs     # VERSION, COMMIT, LONG ("0.2.0 (15a8575)"): the root build.rs reads the commit from git
  cli.rs         # clap derive structs
  paths.rs       # every filesystem root: home, our config + data dirs, PATH, cwd. `Paths::under(tmp)` for tests.
  logging.rs     # tracing -> daily files in <data dir>/logs (CLIWS_LOG sets the level)
  adapters/      # mod.rs (ToolId, Adapter trait, all()/get()), claude.rs, copilot.rs, gemini.rs, codex.rs
  detect.rs      # find a binary on PATH (PATHEXT-aware), run `<tool> --version` with a timeout
  doctor.rs      # `cliws doctor`
  config.rs      # Config, Profile, Workspace, Folder, Appearance; validation (refuses secrets); toml_edit writer
  folders.rs     # `cliws folder ...`: folder tree order (shared by CLI, TUI, window), create/rename/remove
  launcher.rs    # `cliws run`: plan() builds a LaunchSpec (pure, testable), run() spawns it.
                 #   Launch = what a session runs (shell | tool + profile); label "claude:work" <-> FromStr
  layout.rs      # Layout presets a workspace can save (single, columns, rows, main-side, grid) + pane counts
  profiles.rs    # `cliws profile ...` handlers
  workspaces.rs  # `cliws ws ...`: saved folders, icon/color, layout + panes, open as a shell or WT tab
  color.rs       # named colors + #RRGGBB parsing
  icon.rs        # built-in one-color icons (drawn in the workspace color) + custom text
  term.rs        # colored output for plain commands (ANSI on Windows, NO_COLOR, TTY check)
  git/           # the user's git, run for them. mod.rs: read-only status (branch, ahead/behind, counts) + repo_info
                 #   (root, remote, subdir). For the review panel, all through run.rs `Git`: changes.rs (changed
                 #   files), diff.rs (one file's lines), history.rs (log + graph lanes), actions.rs (stage, discard,
                 #   commit, push, pull, undo), partial.rs (blocks and lines), branches.rs, stash.rs,
                 #   operation.rs (merge, rebase, cherry-pick, revert, continue / abort), conflicts.rs, remotes.rs (and
                 #   tags), worktree.rs. For Files: file.rs (a file as committed, blame, ignored, grep).
                 #   testing.rs: throwaway repositories for tests
  files/         # the Files view: guard.rs (`Root`: what in a directory may be read or changed; no login files, nothing
                 #   outside), tree.rs (list, create, rename), text.rs (read, save with a stamp, line endings),
                 #   search.rs (names, contents), table.rs (CSV edits that keep other bytes), remove.rs (Recycle Bin, reveal),
                 #   copy.rs (copy and paste: never over a file, never a login, links left out),
                 #   output.rs (the files a line of a program's output names). For the review panel: worktree.rs (what a new
                 #   worktree gets a copy of, such as .env)
  state.rs       # state.json in the data dir: when each workspace was last used, recently opened folders, the
                 #   window's tabs. Change it through `state::update`
  tabs.rs        # the window's tabs as remembered between runs, and what can come back of them. No program titles
  pty/           # mod.rs: Session = real program in a PTY (portable-pty) + vt100 screen; reader and
                 #   writer threads; answers terminal queries. shim.rs: npm .cmd shim -> node script.js
                 #   shell.rs: a saved command's line -> the user's shell, with cmd's quoting
                 #   starting.rs: ends a program that is still starting when we're killed (Windows)
  tui/           # mod.rs: terminal setup/restore, input thread, event loop
                 # app.rs: all state + key/mouse/output handling   render.rs: drawing (pure)
                 # layout.rs: geometry shared by drawing and mouse hit-tests
                 # keys.rs: key/mouse -> xterm bytes, prefix key   form.rs: text input, menus, workspace form
                 # activity.rs: the waiting-for-input heuristic   resume.rs: the Resume… list and its thread
  history/       # saved sessions. mod.rs: SavedSession (its title), list (order, read_all: several files at once), Filter,
                 #   `cliws history`. ends.rs: only the start and end of a file. How a CLI saves them is in its adapter.
                 #   places.rs: which config dirs to look in, and how the tool is started to use each (`Start`: a profile
                 #   or none; several that share one are never chosen between)
                 #   resume.rs: which one an id means, and `cliws resume`; what it starts is `launcher::resume_plan`
                 #   page.rs: what a Resume… list shows, in the window and the TUI
                 #   (`resume_session_spec` for a tab)
  sync/          # config sync. mod.rs: plan (compare, write nothing) and apply. report.rs: `cliws sync`. shared.rs: the user's shared
                 #   files, refused with a key in them (secrets.rs). servers.rs: what mcp.toml may say. markdown.rs: the shared part
                 #   of an instructions file. settings.rs: the servers in a CLI's settings file; json.rs and toml.rs change them
                 #   there and keep every other byte. commands.rs: the commands to run by hand for Claude Code's, whose file is
                 #   never opened. memory.rs: sync.json, which servers are ours. compare.rs: which lines to show.
                 #   comparison.rs: what the window shows of a plan, and applying only what it showed.
                 #   backup.rs: a copy of each file first, the last 10 runs kept
README.md                # the landing page: what, why, install, quick start, links. Keep it short.
docs/                    # the user guides it links to, one page per feature (install, desktop-window, tui,
                         #   workspaces, files, review, running-clis, history, config-sync, configuration, safety, troubleshooting).
                         #   Detail goes here.
GLOSSARY.md              # the project's own words, and which ones to avoid
specs/                   # specs and tickets of features being built, decisions, test seams. Not in docs/: that ships
                         #   to users in the zip and the installer
.claude/skills/          # next, grill, spec, tickets, build, audit, retro; tdd, e2e, investigate, diagnosing-bugs, fix;
                         #   codebase-design, domain-modeling, improve-codebase-architecture. Each has evals/
.claude/evals/           # the runner for those evals
CONTRIBUTING.md          # for contributors: the hard rules in short, build, checks, pull requests
tests/fixtures/<tool>/   # real but scrubbed sample config + session files
tests/cli_e2e.rs         # runs the real binary's commands
tests/tui_e2e.rs         # drives the real binary's TUI in a PTY
tests/clipboard.rs       # files on the real clipboard, on a window station that isn't the user's (Windows)
tests/killed.rs          # kills a stand-in for the app: no shell is left behind (Windows)
tests/skills.rs          # every skill has an eval, and specs and tickets are well formed
scripts/dist.ps1         # release build + zip + release notes (build.cmd dist); -Installer on CI
scripts/cliws-setup.iss  # the Inno Setup installer, compiled only by the release workflow
.github/workflows/release.yml  # tag vX.Y.Z -> check, dist.ps1, draft GitHub release

desktop/                 # cli-workspaces-app -> cliws-app.exe (Tauri 2)
  src/main.rs    # window setup, exit-poll thread (emits `session-exit`), close-with-running-sessions guard
  src/api.rs     # #[tauri::command]s: overview, save/remove workspace, pick_folder, git_status, sessions
  src/review.rs  # #[tauri::command]s of the review panel: thin wrappers over cli_workspaces::git, and ::files for
                 #   what shows or discards a file
  src/gitops.rs  # #[tauri::command]s of its branch list and ⋯ menu: branches, stash, merge, conflicts, tags, remotes
  src/files.rs   # #[tauri::command]s of Files: thin wrappers over cli_workspaces::files, and one file at a time
                 #   for the asset protocol
  src/web.rs     # #[tauri::command]s of the web addresses in the output: Tauri's URL parser, then cli_workspaces::web.
                 #   `stay_on_page`: a link in a PDF never replaces the window
  src/taskbar.rs # the taskbar button: how many tabs are waiting (drawn over the icon), and the flash
  src/saved.rs   # #[tauri::command]s of Resume…: list and filter saved sessions, check one, start its CLI's resume.
                 #   The page sends only the CLI, the profile and the id
  src/sync.rs    # #[tauri::command]s of Config sync…: compare, apply the comparison on screen, make the shared files
  src/sessions.rs# raw `pty::Pty` per tab; output -> batching thread -> Tauri Channel (raw bytes, ordered)
  tauri.conf.json (decorations off: the UI draws its own title bar), icons/
  capabilities/default.json  # core:default + the window calls the title bar needs (minimize,
                 #   toggle-maximize, close, start-dragging, set-title). Nothing else.
  e2e/           # window.mjs opens the real window and drives it (mouse, keys), project.mjs one on a directory
                 #   with files; *.test.mjs are the tests
  ui/            # plain HTML/CSS/JS ES modules, no bundler. ui/README.md is the contract between them:
                 # index.html, api.js (all backend calls), app.js (the overview, menus, shortcuts, wiring), tabs.js
                 # (tabs and panes: layouts, names, badges, opening and closing), launches.js (what can run in a pane, and where), sidebar.js
                 # (workspaces, folders and open tabs, its search, recent folders), statusbar.js (messages, git),
                 # dialogs.js (menus, confirm, what every dialog needs), forms.js (the workspace, folder,
                 # worktree and settings forms), commands.js (a workspace's saved commands there), terminals.js (TerminalSession:
                 # one xterm.js + one backend session), findbar.js (finds in its output, Ctrl+Shift+F),
                 # titlebar.js (drag region, sidebar toggle,
                 # min/max/close, window title), attention.js (when the taskbar button counts and flashes, and
                 # which waiting pane is next), news.js (whether a screen has something the user hasn't seen),
                 # icons.js (line SVGs built with DOM calls), parts.js (small helpers the modules share: el, button,
                 # iconButton, errorText, ...),
                 # theme.css (every color and size, dark and light), theme.js (which one is on), actions.js (what the
                 # window can do, with its keys), shortcuts.js (the list of keys), startscreen.js, sidebarwidth.js,
                 # tooltip.js (the window's own tooltips for every `title`), lasttabs.js (remembers the open tabs,
                 # offers them on the start screen; brings back closed ones), resume.js (Resume…: pick a saved session), style.css, the review panel
                 # (review.js + review.css, history.js, diffview.js, comments.js, gitmenu.js, stashes.js,
                 # prompts.js: pick from a list, ask for text), jump.js (go to a tab, workspace or file by
                 # typing, or run an action after `>`, Ctrl+Shift+P), matching.js (names by typed words, for it and the sidebar's search), Files
                 # (files.js, documents.js, codeview.js, markdown.js, diagram.js, notebook.js, media.js,
                 # tableview.js and their css, links.js), outputlinks.js (Ctrl+click on a path or web address in
                 # the output), webaddress.js (the menu of an address: all of it, to open or copy),
                 # sync.js (Config sync…, from Settings: what each CLI would get, Apply, commands to copy),
                 # vendor/ (xterm.js 6, monaco 0.52.2, markdown-it 14, mermaid 11; all MIT, each with a README on how it was made)
```

The app's own files (via `directories::BaseDirs`):
- Config: `%APPDATA%\cli-workspaces\config.toml` (profiles, workspaces). `shared\instructions.md` and `shared\mcp.toml` next to it are what config sync writes into the tools' own files.
- Data: `%LOCALAPPDATA%\cli-workspaces\` holds `state.json` (recent workspaces, the window's tabs), `sync.json` (which MCP servers config sync wrote), `logs/` and `backups/` (what config sync changed, as it was before).
- `CLIWS_HOME=<dir>` moves both under `<dir>\config` and `<dir>\data`. Use it to try things without touching the real config.

### The Adapter trait
An *adapter* is one small file per CLI that describes that tool to CLI Workspaces: its command name, where it keeps settings and sessions, its official API-key env var, and its config-dir env var. Adapters describe tools; they never run or control them.
**Every tool-specific fact lives in that tool's adapter and nowhere else.** The rest of the code talks only to the trait. Rough shape, refine as needed:

```rust
pub trait Adapter {
    fn id(&self) -> ToolId;
    fn detect(&self, paths: &Paths) -> Option<Installed>;          // resolved binary + version
    fn launch_spec(&self, profile: &Profile) -> LaunchSpec;         // program, args, env, cwd
    fn instructions_file(&self) -> Option<&'static str>;           // in its config dir; config sync writes its part there
    fn servers_file(&self) -> Option<ServersFile>;                 // its settings file with MCP servers, and how it wants one written
    fn server_commands(&self) -> Option<ServerCommands>;           // or its own commands for them, which the user runs
    fn saved_sessions(&self, config_dir: &Path) -> Vec<SavedSession>;
    fn resume_spec(&self, session: &SavedSession) -> Option<Vec<OsString>>;  // arguments; None: it can't
    fn asides(&self) -> &'static [&'static str];                   // how the notes start that it writes by itself: no news
    fn idle_hint(&self, screen: &vt100::Screen) -> bool;           // "waiting for input?"
}
```
Adding a CLI means adding one adapter file and registering it in `adapters::all()`. No other module should need to change.

### Threading model
Desktop: Tauri runs its own async runtime. Commands that block (git, folder picker, spawning) are `async` and
use `spawn_blocking` where needed; sync commands run on the main thread, so keep them trivial (write/resize).
Each session has a reader thread (portable-pty) feeding a batching thread that sends raw bytes over a Tauri
`Channel` (ordered); xterm.js does all terminal emulation in the window. One thread polls for exits.

CLI/TUI: no async runtime in v1. Each PTY session gets a reader thread that sends output bytes over a channel to the TUI thread. The TUI thread owns all state, feeds the bytes into that session's `vt100::Parser`, and redraws. Add tokio only when there is a concrete need.

## Tool facts

These are undocumented internals that change between releases. Keep them inside the adapters, and update this table when you verify something. ✅ means checked on this machine (Claude Code 2.1.345, Gemini CLI 0.32.1 (since updated itself to 0.73.0; what a row says about that version was read in its source, not tried, and the rest not re-checked), Copilot CLI data dir present; what a row says about its SDK was read in the type docs of the one VS Code ships, `@microsoft/copilot-sdk` 2.0.12-unstable, not tried). ❓ means not verified yet.

| | Claude Code | GitHub Copilot CLI | Gemini CLI | Codex CLI (not installed) |
|---|---|---|---|---|
| Binary (Windows) | ✅ `~\.local\bin\claude.exe` (native) | ❓ `copilot` (not on PATH here; used through VS Code) | ✅ `%APPDATA%\npm\gemini.cmd` (npm shim) | ❓ `codex` |
| Instructions file | ✅ `CLAUDE.md` (from 2.1.277 also a project's `AGENTS.md` when it has no `CLAUDE.md`: its docs) | ❓ `AGENTS.md`, `.github/copilot-instructions.md` | ✅ `GEMINI.md` | ❓ `AGENTS.md` |
| User-wide instructions (by their docs, not tried) | `CLAUDE.md` in its config dir. HTML comments are taken out before the model sees it | ❓ `~/.copilot/copilot-instructions.md` | `~/.gemini/GEMINI.md`, which Gemini may add to itself | ❓ `~/.codex/AGENTS.md`; a non-empty `AGENTS.override.md` next to it is read instead |
| User settings | ✅ `~/.claude/settings.json` | ✅ `~/.copilot/settings.json`, `~/.copilot/config.json` (not plain JSON: may have comments) | ❓ `~/.gemini/settings.json` | ❓ `~/.codex/config.toml` |
| User MCP servers | ❓ `~/.claude.json` `mcpServers`, never opened; project `.mcp.json`. By its docs `claude mcp add --scope user [--env K=V] [--header "A: B"] --transport stdio\|http <name> <url, or -- command args>` (a name right after `--env` is taken for one more variable; that it fills in `${NAME}` for a user's server is only implied) and `claude mcp remove`, which also forgets a sign-in; its own names: `workspace`, `claude-in-chrome`, `computer-use`. Tried with a stand-in: PowerShell 5.1 drops double quotes in arguments, and a `claude.ps1` from npm loses a `--` without quotes | ❓ `~/.copilot/mcp-config.json`: `mcpServers`, each with `type` `local` or `http` and `tools`; "shell-style environment variable expansion" (its docs) | ❓ `mcpServers` in settings.json (its docs, 0.73.0: `httpUrl` for streamable HTTP; `$NAME` is filled in for text anywhere in the file, empty when it isn't set; a server gets `*TOKEN*`, `*KEY*` and the like only when its `env` lists them; no `_` in a name) | ❓ `[mcp_servers.<name>]` in config.toml: `command`, `args`, `env`, `env_vars`, or `url`, `bearer_token_env_var`, `env_http_headers` (its docs) |
| Config-dir override (profiles) | ❓ `CLAUDE_CONFIG_DIR` (by its docs settings, sessions and plugins move there; not tried here) | ❓ `COPILOT_HOME`, in place of `~/.copilot`: sessions, config and all (its SDK). Not known whether its login moves too, so `config_dir` is refused | ❓ `GEMINI_CLI_HOME`, another home dir with `.gemini` in it (0.73.0: its docs and source; a profile sets it with `--env`) | ❓ `CODEX_HOME` |
| API-key env (refused in profiles, never stored) | ❓ `ANTHROPIC_API_KEY` | ❓ `GH_TOKEN` / `GITHUB_TOKEN` | ❓ `GEMINI_API_KEY` | ❓ `OPENAI_API_KEY` |
| Session files | ✅ `~/.claude/projects/<cwd, every character but a-z 0-9 as ->/<uuid>.jsonl` (the case of the drive letter varies; `/cd` moves a session), one JSON record a line | ✅ `~/.copilot/session-state/<uuid>/events.jsonl` (one JSON event a line: `type`, `data`, `timestamp`; `user.message` has what was typed in `data.content`) + `workspace.yaml` (`key: value` lines: `cwd`, `name` is the title, `client_name` says who made it, `vscode-agent-host` for VS Code); many directories have only a `*.lock`; also `~/.copilot/session-store.db`. ❓ From its SDK: `data.source` `skill-...` / `agent-...` is a message that isn't the user's, `detachedFromSpawningParentSessionId` in `session.start` marks one Copilot runs by itself | ✅ `~/.gemini/projects.json` maps cwd -> slug; per-project data in `~/.gemini/tmp/<slug>/`, chats in `chats/session-<time>-<first 8 of the id>.jsonl` there, one JSON record a line (seen). ❓ From the source of 0.73.0: `.project_root` next to `chats/` has the directory too (on Windows in lower case), changes are `$set`, `$patch` and `$rewindTo` records, `$set.summary` is the title, `kind: "subagent"` is a subagent's, and an older `.json` is all in one record | ❓ `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` |
| Notes it writes by itself | ❓ A recap, three minutes after the last turn when the terminal has lost the focus (its docs), a line that starts with `※ recap:` (a bug report); seen here only as `away_summary` records in session files, about 180 s after a turn. Off: `/config`, Session recap | ❓ | ❓ | ❓ |
| Resume | ✅ `claude --resume <id>`, `-c` latest | ❓ `copilot --resume <id>`, `--continue` (so `cliws resume` refuses Copilot's; also not known: whether it finds one made in VS Code) | ✅ `gemini --resume <latest\|index>`, `--list-sessions` (0.32.1). ❓ `--resume <whole id>` (0.73.0: its docs and source; not tried) | ❓ `codex resume <id>` |

Never open `session-store.db` (or any tool's database) for writing, and open it read-only only if the tool isn't holding a lock. Prefer the plain files.

Gemini looks for a session only in *the project of the directory it's started in*, so launch it in that cwd. In the source of 0.73.0 (read, not tried) `--resume` compares its argument with whole ids first and only then takes a number for an index in its list, so the adapter passes the id. An older version may know only `latest` and an index, and then can't find it. Its `--help` still speaks of an index only.

## Rules

### Never damage the user's real tool configs
- `sync` is a dry run by default. It prints a diff and writes only with `--apply`.
- Before writing any tool file, copy it to `<data dir>/backups/<timestamp>/<tool>/`.
- Merge, never replace. Touch only what CLI Workspaces owns:
  - Markdown: only the region between `<!-- cliws:begin -->` and `<!-- cliws:end -->`.
  - JSON: preserve unknown keys and key order (`serde_json` with the `preserve_order` feature).
  - TOML: preserve comments and order. Write with `toml_edit`, not `toml`. For a tool's file even that isn't enough: it changes line endings and a missing last one, so `sync/toml.rs` only asks it where a table is.
- `history` is **read-only**. Never modify, move or lock session files.
- **Tests never touch the real home dir.** Every path comes from `Paths`, and tests build one on a `tempfile::TempDir`.

### No secrets
- CLI Workspaces stores no secrets, so there is no keyring code and no secret type. Don't add one.
- `Profile::validate` refuses: env names in any adapter's `api_key_vars()` or containing TOKEN, SECRET, PASSWORD, AUTH, COOKIE, API_KEY and so on; values shaped like known tokens (`sk-`, `ghp_`, `github_pat_`, `AIza`, ...); and args such as `--api-key` / `--token=...`. Error messages show at most 4 characters of the offending text.
- Git remote URLs can carry credentials (`https://user:token@host/...`). Always pass them through `git::clean_remote` before showing or logging them, and git's own messages through `git::scrub` (`Git` already does).
- Review comments quote source code: they stay in the window's sessionStorage, never in config, state or logs.
- Never log env var values.

### Plain command output
- Color only when stdout is a terminal and `NO_COLOR` is unset (`term::color_enabled`). On Windows that also turns on ANSI processing for the console.
- Align columns by display width (`unicode-width`), not `chars().count()`: emoji take two cells.
- A closed stdout (`cliws ws list | head`) exits quietly with 0 (panic hook in `main.rs`).

### Windows process spawning
- Resolve executables with the `which` crate, which honors PATHEXT. Plain `Command::new("gemini")` won't find `gemini.cmd`.
- npm-installed CLIs are `.cmd`/`.bat` shims. Run them through `cmd.exe /d /c` and escape args carefully (Rust CVE-2024-24576, "BatBadBut"). Where practical, resolve the shim to `node <script.js>` and run that directly instead.
- ConPTY needs Windows 10 1809+. Pass terminal resizes on to every PTY.

### Git
- Reads go through `Git::read` (`--no-optional-locks`, no external diff or textconv programs, output capped), so polling never gets in the way of a CLI's git. Commands that change something go through `Git::write` and run only from a user's click, with their hooks and settings.
- Never `--force`, `--amend`, `--no-verify`, or an automatic merge / rebase. Pull is fast-forward only. `worktree remove` is never forced.
- Paths go through stdin as literal pathspecs (`write_paths`) and must stay inside the repository; names of branches and commits are checked before use, so nothing is ever taken for an option.
- Discard re-reads the status first and does nothing if any path isn't listed anymore. The UI asks before calling it.
- `Git` doesn't know which files are a CLI's own. A command that shows a file's lines or throws them away goes through
  `files` (`files::diff`, `discard_all`, `apply_part`, `settle_conflict`, `settle_file`), which asks `files::guard` first.
  So does `copy_to_worktree`, which puts what `.worktreeinclude` lists into a new worktree: never a login, never over a
  file that's there, and only the numbers are logged.
- Also never: `branch -D`, `switch --discard-changes`. Merge, rebase, cherry-pick and revert start only when the user picks them. What git refuses is shown, with the command for a terminal where there is one.
- `Git::write` runs git in English (`LANGUAGE=en`) and without an editor, so its refusals can be recognized. A stash is known by its commit id, never by `stash@{n}`; blocks and lines by position plus `FileDiff::key`.

### TUI
- While the TUI is active, nothing but ratatui writes to stdout/stderr. Logs go to a file through `tracing` + `tracing-appender`.
- Always restore the terminal (raw mode off, leave the alternate screen) on normal exit **and on panic**. Install a panic hook.
- Keys pass through to the focused session by default. The prefix key (default **Ctrl+]**, `[tui] prefix` in config.toml) makes the next key a cliws command. Ctrl+A/Ctrl+B are taken by shells and Claude Code, and VS Code's terminal grabs Ctrl+Q on Windows. Pressing the prefix twice sends it to the session.
- The only bytes CLI Workspaces writes to a session on its own are standard terminal answers to the program's queries (cursor position `CSI 6n`, status `CSI 5n`, device attributes `CSI c` / `CSI > c`), in `pty::Responder`. portable-pty creates the ConPTY with `PSEUDOCONSOLE_INHERIT_CURSOR`, so Windows waits for the cursor-position answer before the program starts. Never add anything else that writes to a session unprompted.
- Windows delivers a paste as a burst of key events (crossterm reads console input records), so `app::paste_text` treats a burst of plain keys containing Enter as one paste, sent bracketed when the program asked for bracketed paste (ESC is stripped from the body).
- The vt100 screen is drawn by `render::draw_screen` (our own; `tui-term` isn't used, to avoid coupling vt100 and ratatui versions).
- Background tabs never redraw unless their badge changes. Redraws are capped at ~60 fps, and git status runs on a background thread.
- "Waiting for input" detection is a heuristic in `tui/activity.rs`: new output you haven't seen, then quiet for 1.5 s, or a BEL. Keep it in one place so it can be tuned. The window (`terminals.js`, `news.js`) also wants a new line on the screen, since programs draw the same one again when they lose the keyboard; the TUI never tells them that. An adapter `idle_hint` can be added later.
- Tests: `render.rs` snapshot tests (insta, `src/tui/snapshots/`) for frames; `tests/tui_e2e.rs` runs the real binary in a PTY, creates a workspace, opens a shell tab, runs `echo`, and quits. Run it with `-- --nocapture` to see the screens.

### Desktop window
- Same hard rules as everything else. The UI writes to a session only what xterm.js emits from `onData` /
  `onBinary` (the user's keys and pastes, and xterm.js's standard answers to terminal queries, which ConPTY
  needs at startup). No buttons or features that send text to a session.
- A web address in the output or a PDF opens only through its menu (`webaddress.js`), which shows all of it first. What is
  shown and opened is the address as `web::WebAddress` writes it, plain ASCII, never the program's own text.
- No network: the CSP allows only `'self'` and Tauri IPC. No CDNs, web fonts or remote images. xterm.js is vendored.
  The CSP doesn't cover the window's own address, so `web::stay_on_page` refuses to leave the page, and since WebView2 asks
  the site before it hears that, `additionalBrowserArgs` in tauri.conf.json (wry's defaults, plus the last one) lets it
  find no host at all.
- Workspace names, folders, profile names and program titles are untrusted text in the UI: build DOM with
  `textContent`, never `innerHTML` with data. No inline scripts or handlers (CSP).
- Every workspace change goes through the same library functions as the CLI (`workspaces::create / update /
  rename_quietly / forget`), so validation and the no-secrets rules are identical.
- Commands that capture output (`detect::capture`, used for git and versions) set `CREATE_NO_WINDOW`, or every
  git call from the GUI process would flash a console window.
- The native title bar is off (`decorations: false`); `ui/titlebar.js` draws a VS Code-style one. Its close
  button goes through the normal close request, so the running-sessions guard in `main.rs` still applies.
  Tauri keeps edge resizing and the shadow for frameless windows on Windows.
- Tooltips are the window's own (`ui/tooltip.js`): every `title` becomes `data-tip` as soon as it's set, and
  one styled element shows it, updated in place. Native ones blinked whenever a title changed, which tab
  titles do many times a second while a CLI animates its terminal title. Use `setTip` for text that changes.
- Colors and sizes come from `ui/theme.css`, never from another style sheet, and work in both themes: look at a new
  component in dark and in light. Why it looks as it does: `specs/decisions/window-look.md`. `api::window_theme` gives
  Mica / Acrylic the page's theme.
- What the window can do is an **action** in `ui/actions.js`: shortcuts, jump box, start screen and the list of keys all
  come from it. An action never writes to a session.
- App shortcuts are Ctrl+Shift+letter (like Windows Terminal) plus Ctrl+Tab / Ctrl+1-9, handled in a
  capture-phase listener so the terminal never sees them. Ctrl+C copies only when there's a selection.
- Folders: the sidebar is `overview.tree` (from `folders::tree`) minus the contents of closed folders (closed
  set in localStorage). Workspaces and folders can be dragged onto folders; HTML5 drag and drop needs
  `dragDropEnabled: false` in tauri.conf.json (Tauri's file drop would take the events on Windows).
- Files: every read and write goes through `files::guard::Root`. A save carries the stamp of what was read and
  writes nothing when the file changed (`text::save`); only the user's Overwrite skips that. Text is compared by
  the editor's version, so a file whose bytes the editor can't keep (mixed line endings) is locked until the user
  agrees. The asset protocol's scope is empty in tauri.conf.json; `file_allow` adds one guarded file at a time, and
  for the PDF frame (which can't have a sandbox) only one that starts like a PDF.
  Monaco runs without its TypeScript, CSS and HTML workers (`specs/decisions/vendored-editor.md`). A viewer's
  contract is in `ui/README.md`; one that can be typed in has `editing` and `commit()`, or closing loses text.
- See-through window: tauri.conf.json has `transparent: true`; `api::apply_backdrop` turns Mica / Acrylic on
  and clears the webview's own background (an opaque one when there's no backdrop, so nothing flashes at
  start). The page paints only the frame with `--alpha` (once, so it never stacks), and the cards on it as a tint;
  menus and dialogs stay solid. Terminals then draw no background (`setSeeThrough` in terminals.js), and style.css clears
  the black that xterm.css puts behind the canvas.
- Split tabs: a tab holds 1-4 panes in a preset layout (`layout.rs` ids); each pane is its own
  `TerminalSession`, or empty with a picker. A pane starts a program only when the user picks it or saved it in
  the workspace's layout; never on its own. Reopening the tabs of last time on a click, or a closed one with Ctrl+Shift+Z,
  starts only shells.
  Only the focused pane is marked seen (plus every pane for a few
  seconds after the tab is shown or resized, since programs redraw), so a quiet pane with new output shows the
  waiting dot. Alt+Arrow moves between panes only in split tabs; otherwise it goes to the program.
- After a page reload the old sessions are unreachable, so the UI calls `reset_sessions` at start.
- Test the real window by launching it with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>`
  and driving it over the Chrome DevTools Protocol (evaluate JS, dispatch keys, take screenshots).

### Parsing session files
The formats are undocumented and change. Parse line by line, skip lines that fail (log them at `debug`), and keep going. One bad file must never fail the whole index. Test against fixtures in `tests/fixtures/<tool>/`, and scrub them of real content first.

### Code style
- `anyhow::Result` in `main.rs`/CLI glue; `thiserror` error enums in library modules.
- No `unwrap()`/`expect()` outside tests, except for impossible states, with a comment saying why.
- Prefer std and small crates. Ask before adding a heavy dependency.
- Snapshot-test rendered output (sync diffs, TUI frames via ratatui's `TestBackend`) with `insta`.

## Versioning

One version for both crates: `[workspace.package] version` in the root Cargo.toml (`version.workspace = true`
in both packages; tauri.conf.json has no version, so Tauri reads Cargo's). The root `build.rs` adds the git
commit (`-dirty` with uncommitted changes) for `cliws --version`, the logs and the window. Until 1.0 each
milestone bumps the minor version; record changes in CHANGELOG.md.

### Releases
Each version is a GitHub release with two Windows downloads, `cliws-<version>-windows-x64-setup.exe` (the
installer) and `cliws-<version>-windows-x64.zip` (portable: both exes, README, docs/, CHANGELOG, LICENSE), whose notes
are that version's CHANGELOG.md section plus install steps and SHA-256 sums. Write CHANGELOG entries for people
using the app. `scripts/dist.ps1` does the build and packaging; `build.cmd dist` runs it (zip only), and
`-Tag vX.Y.Z` makes it strict (tag = Cargo version, clean tree, dated CHANGELOG heading).

The installer is `scripts/cliws-setup.iss` (Inno Setup 6), built **only by GitHub Actions**: the workflow
installs Inno Setup on the runner (`choco install innosetup`) and runs `dist.ps1 -Installer`. Don't install
Inno Setup on the dev PC, and don't make local builds depend on it. The installer is per user with no admin
prompt: `%LOCALAPPDATA%\Programs\cli-workspaces` (the folder the zip steps in docs/install.md use), a Start menu entry,
the folder on the user PATH (optional task; the uninstaller takes it out and leaves the rest of PATH, and its
registry type, as it was), upgrades in place (fixed `AppId`, never change it), and a note when WebView2 is
missing. It never touches the config and data folders.
1. Set the version in the root Cargo.toml (if it changed), and turn `## X.Y.Z (unreleased)` into
   `## X.Y.Z (YYYY-MM-DD)` with today's date. Run `build.cmd check`, commit, push.
2. Push the tag: `git tag vX.Y.Z` then `git push origin vX.Y.Z`. `.github/workflows/release.yml` runs `build.cmd
   check` and `dist.ps1 -Installer -Tag` on `windows-latest` and creates a **draft** release with both
   downloads; publish it on GitHub after a look. Tags with a `-` (`v0.3.0-beta.1`) become pre-releases.
   Actions > Release > Run workflow makes a test build (artifact only, no release).
3. Without Actions (zip only, no installer): `build.cmd dist -Tag vX.Y.Z`, then on GitHub draft a release for
   the tag, paste `dist\cliws-X.Y.Z-notes.md` as the notes and attach the zip.
4. Start the next section: `## X.Y.Z+1 (unreleased)` (fixes and small features between milestones), or
   `## X.Y+1.0 (unreleased)` once the next milestone lands.

Downloaded exes must start on a clean PC: both link the VC runtime statically (`static_vc_runtime()` in the
root build.rs; tauri-build does it for cliws-app) and `dist.ps1` fails if either imports `vcruntime140.dll`.
The exes aren't code-signed.

## Key crates

`clap` (derive), `serde`, `serde_json` (preserve_order), `toml`, `toml_edit`, `directories`, `anyhow`, `thiserror`, `which`, `ctrlc`, `unicode-width`, `unicode-normalization` (search without accents), `time` (dates in session files), `windows-sys` (console mode, the Recycle Bin, the clipboard, opening the browser), `portable-pty`, `vt100`, `ratatui`, `crossterm`, `tracing`, `tracing-subscriber`, `tracing-appender`. Desktop crate: `tauri` 2, `tauri-plugin-dialog` (folder picker), `tauri-build`; xterm.js 6 + fit/webgl/unicode11 addons, Monaco, markdown-it and Mermaid vendored in `desktop/ui/vendor`. Dev: `tempfile`, `insta`. Later, if history search gets slow: `rusqlite` (bundled, FTS5).

## Milestones

Build these in order. Each one is usable on its own. Terminal management is the main goal, so the TUI comes right after the launcher it's built on.

- **M0 Scaffold** (done): cargo project, clap skeleton, `Paths`, file logging, and `cliws doctor` (lists detected CLIs, versions, config and session paths; also verifies the ❓ rows above).
- **M1 Launcher + profiles** (done): our `config.toml`, `profile add/list/show/rm`, `cliws run <tool> --profile P`. No secrets.
- **M1.5 Workspaces** (done): `cliws ws ...` with built-in or custom icons in the workspace color, recent-first order, and repository + branch in `ws list` / `ws show`.
- **M2 Multi-session TUI** (done): tabs of PTY sessions (a plain shell or an AI CLI), a new-session picker (workspace + tool + profile), focus switching, a waiting-for-input badge, close/restart a tab. Layout:

  ```
  +-- Workspaces ------+-- [🚀 api: shell] [🚀 api: claude*] [📚 docs: gemini] --------+
  | [+ New workspace]  |                                                            |
  | > 🚀 api     2m    |   (the focused session's terminal, passed through as-is)   |
  |   📚 docs    3h    |                                                            |
  |   🧪 sandbox 2d    |                                                            |
  +--------------------+------------------------------------------------------------+
  | Ctrl+] prefix: n new  w workspaces  1-9 switch  x close    main ^1 ~2 ?1 (git) |
  +---------------------------------------------------------------------------------+
  ```
  - **Left sidebar**: workspaces, most recently used first (from `state.json`), each with its icon and color. Enter opens a menu: a shell, each installed CLI, or a profile, started in that folder.
  - **[+ New workspace] button** at the top of the sidebar: click it (mouse) or press the hotkey. It asks for name, folder (default: current), icon and color, then saves it the same way `cliws ws add` does.
  - **Bottom-right**: git status of the active tab's folder (`git::GitStatus` display), refreshed every few seconds on a background thread, never blocking the UI thread.
  - Tab titles use the workspace's icon and color.
- **M2.5 Desktop window** (done, 0.2.0): `cliws-app` (Tauri 2 + xterm.js) with the M2 layout, workspace create/edit/remove dialogs with icon and color pickers, a native folder picker, copy/paste, text size, and the waiting badge. `cliws` with no command opens it; the TUI moved to `cliws tui`. Also: split tabs (1-4 panes in preset layouts) and saved workspace layouts, VS Code-style git status, one shared version.
- **M2.6 Review panel** (done): `git/` and the desktop review panel: changes with line comments and "Copy review", commit graph and history, stage / commit / discard / push / pull, worktrees. Not in the CLI or TUI yet. Left out on purpose: sending comments to a session, AI commit messages, creating pull requests (they'd need to drive a CLI or call an API).
- **M2.7 Files** (done): `files/` and the desktop Files view: tree, search, editor, viewers. Spec: `specs/files/spec.md`. Not in the CLI or TUI. Left out on purpose: anything that runs a file, goes online or types into a session (format on save, notebook kernels, remote pictures, "send to CLI"), and language servers.
- **M2.8 Git operations** (done): branches (from the status bar too), stash, merge / rebase / cherry-pick / revert with conflicts, blocks and lines, undo, sync, tags, remotes. Spec: `specs/git-operations/spec.md`. Not in the CLI or TUI. Left out on purpose: force push, amend, `branch -D`, fetching on a timer, cloning.
- **M3 Session history**: adapters list saved sessions as `SavedSession` (tool, directory, last used, title, first prompt, id), plus `history <query>`, `resume <id>`, and a **Resume…** list (desktop and TUI) that opens the resumed session in a new tab. No index on disk. Spec: `specs/saved-sessions/spec.md`.
- **M3.1-M3.6** (agreed specs with tickets; `/next` shows how far each is): reopen the last tabs on a click (`specs/reopen-tabs/`), notice a waiting session from outside the window (`specs/attention/`), copy the files git ignores into a new worktree (`specs/worktree-files/`), one box to jump to a tab, workspace or file (`specs/jump/`), search the output and open the paths in it (`specs/terminal-find/`), saved commands as panes (`specs/saved-commands/`). Left out on purpose: a background process that keeps programs alive after the window closes, reading usage limits with a CLI's login, hooks in a CLI's settings.
- **M4 Config sync** (done): `shared/instructions.md` + `shared/mcp.toml` written to each tool, with diff / backup / `--apply`. Claude Code's MCP servers are in `~/.claude.json`, which is never opened, so for those the user gets commands to run. Not in the TUI. Spec: `specs/config-sync/spec.md`.
