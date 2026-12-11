# CLAUDE.md

Guidance for Claude Code when working in this repository.

## Project

**termdock** is a single Rust binary that makes it easier to manage the terminals I run AI coding CLIs in: Claude Code, GitHub Copilot CLI, Gemini CLI, Codex CLI, and others later. It has five features:

1. **Multi-session TUI** (done; `termdock` with no command): a managing frame around real terminals. Workspaces on the left with a **+ New workspace** button, sessions as tabs on top, git status of the active tab's folder in the bottom-right corner, and the focused session's real terminal in the middle. Tabs show which session is waiting for input.
2. **Workspaces** (done): named, saved folders with an icon and a color, listed most recently used first, each showing the git repository it belongs to and its branch. Several workspaces can point at the same folder, and they can be renamed. A workspace only remembers a folder: opening one starts a plain shell there (a colored Windows Terminal tab when possible), never an AI CLI. `termdock run claude -w api` starts a CLI in a workspace's folder.
3. **Launcher + profiles** (done): `termdock run claude --profile work` starts a CLI with the right config folder, start folder, args and plain env vars. Never keys or tokens.
4. **Session history** (planned): index past sessions from every CLI, search them, and resume one from a single place.
5. **Config sync** (planned): one shared source for instructions and MCP servers, written out to each CLI's own format (CLAUDE.md / GEMINI.md / AGENTS.md, settings.json / config.toml).

### Wrap, never rewrite (hard rule)
termdock **manages** the real CLIs. It does **not** re-implement or replace any of them.
- It spawns the real installed binaries (`claude`, `copilot`, `gemini`, `codex`) in real PTYs and passes keystrokes and output through untouched.
- It has no chat UI of its own and never calls a model API (Anthropic, OpenAI, Google, GitHub). There is no prompt handling and no agent loop.
- It does not re-implement a tool's own features: tools, permissions, slash commands, MCP clients, auth/login. If a tool can do it, termdock launches the tool to do it.
- It touches tool data only on disk: it reads config and session files, and edits configs only through `sync`, under the rules below.
- If a proposed feature would require understanding or driving a tool's conversation, it is out of scope. Say so instead of building it.

### Account safety: nothing that could get an account banned (hard rule)
termdock must look, to every provider, exactly like the user running the official CLI by hand in a normal terminal. Never build any of the following, even if asked casually. If a request needs one of them, refuse and explain why.
- **No credential handling for the tools.** Never read, copy, extract, export, decrypt or reuse a CLI's login tokens or OAuth credentials (for example `~/.claude/.credentials.json`, Copilot/GitHub tokens, anything in the OS keychain that a tool stored). Each CLI logs in by itself, through its own `login` flow.
- **No direct API traffic.** No HTTP calls to Anthropic, OpenAI, Google or GitHub. No proxying, intercepting or rewriting a tool's network traffic. No spoofed user agents or client ids. No using a subscription login outside its own official CLI.
- **No automation of the conversation.** termdock never types into a session on its own: no auto-prompting, auto-approve, auto-"continue", scheduled prompts, or keystroke macros sent to a CLI. Only keys the user actually presses get forwarded.
- **No limit evasion.** No rotating or switching accounts or keys to get around rate limits or usage caps, and no automatic retry loops. Profiles exist to keep separate legitimate accounts apart (for example work vs personal), and the user always picks one by hand.
- **No tampering.** Never patch, wrap-inject, hook or modify the CLI binaries or their processes, and never edit their internal state files (credentials, caches, session databases). `sync` may edit only the user-facing config files listed under Rules.
- **No secrets stored, ever.** termdock never stores an API key, token, password or cookie: not in config, state, logs, the OS keyring, or anywhere else. Profiles refuse secret-looking env names, token-shaped values and flags such as `--api-key`. If the user has a key in their own environment, child processes inherit it unchanged and termdock never reads or records it.
- **Local only.** Session history and logs stay on this machine. Nothing is uploaded or sent anywhere.

Primary platform: **Windows 11** (PowerShell / Windows Terminal). It must also build and run on Linux and macOS.

Status: M0 (doctor), M1 (launcher + profiles), M1.5 (workspaces) and M2 (the TUI) are done and tested. Next is M3, session history.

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
build.cmd release            :: cargo build --release  -> target\release\termdock.exe
build.cmd run doctor         :: cargo run -- doctor   (anything after "run" goes to termdock)
build.cmd test               :: cargo test
build.cmd test <name>        :: single test by name substring
build.cmd fmt                :: cargo fmt
build.cmd check              :: fmt --check + clippy -D warnings + test (run before calling a task done)
```

From the Bash tool, call it as `cmd.exe //d //c ".\\build.cmd <args>"`. Claude Code sets `NoDefaultCurrentDirectoryInExePath=1`, so cmd won't run a script from the current folder unless it's written `.\build.cmd`.

A task is done only when `build.cmd check` passes.

## CLI surface

```
# done
termdock doctor [--json]                 # installed CLIs, versions, config + session paths
termdock run [tool] [-p PROFILE] [-w WORKSPACE] [-- <args passed to the tool>]
termdock profile list | show <n> | add <n> --tool T [--cwd] [--config-dir] [--env K=V] [--arg A] [--force] | rm <n>
termdock ws list | show <n> | icons | colors
termdock ws add <n> [DIR] [--icon I] [--color C] | set <n> [--dir] [--icon|--no-icon] [--color|--no-color]
termdock ws rename <old> <new> | rm <n> | path <n> | open <n> [--here]
termdock config path
termdock                                 # the TUI (no command)
# planned
termdock history [query] [--tool T] [--project DIR]   # M3
termdock resume <session-id>             # M3
termdock sync [--tool T] [--apply]       # M4, dry-run diff by default
```

## Architecture

Start as **one binary crate**. Split it into a Cargo workspace (core lib / tui / bin) only if compile times become painful.

```
src/
  main.rs        # parse args, set up logging, dispatch, exit with the child's code. Keep thin.
  lib.rs         # module list; everything below is a library so tests can reach it
  cli.rs         # clap derive structs
  paths.rs       # every filesystem root: home, termdock dirs, PATH, cwd. `Paths::under(tmp)` for tests.
  logging.rs     # tracing -> daily files in <data dir>/logs (TERMDOCK_LOG sets the level)
  adapters/      # mod.rs (ToolId, Adapter trait, all()/get()), claude.rs, copilot.rs, gemini.rs, codex.rs
  detect.rs      # find a binary on PATH (PATHEXT-aware), run `<tool> --version` with a timeout
  doctor.rs      # `termdock doctor`
  config.rs      # Config, Profile, Workspace; validation (refuses secrets); toml_edit writer
  launcher.rs    # `termdock run`: plan() builds a LaunchSpec (pure, testable), run() spawns it
  profiles.rs    # `termdock profile ...` handlers
  workspaces.rs  # `termdock ws ...`: saved folders, icon/color, open as a shell or Windows Terminal tab
  color.rs       # named colors + #RRGGBB parsing
  icon.rs        # built-in one-color icons (drawn in the workspace color) + custom text
  term.rs        # colored output for plain commands (ANSI on Windows, NO_COLOR, TTY check)
  git.rs         # read-only git: status (branch, ahead/behind, counts) + repo_info (root, remote, subdir)
  state.rs       # state.json in the data dir: when each workspace was last used (recent list)
  pty/           # mod.rs: Session = real program in a PTY (portable-pty) + vt100 screen; reader and
                 #   writer threads; answers terminal queries. shim.rs: npm .cmd shim -> node script.js
  tui/           # mod.rs: terminal setup/restore, input thread, event loop
                 # app.rs: all state + key/mouse/output handling   render.rs: drawing (pure)
                 # layout.rs: geometry shared by drawing and mouse hit-tests
                 # keys.rs: key/mouse -> xterm bytes, prefix key   form.rs: text input, menus, workspace form
                 # activity.rs: the waiting-for-input heuristic
  history/       # (M3) tool session files -> common SessionMeta; search; resume
  sync/          # (M4) shared instructions + MCP -> per-tool files, with diff / backup / apply
tests/fixtures/<tool>/   # real but scrubbed sample config + session files
```

termdock's own files (via `directories::BaseDirs`):
- Config: `%APPDATA%\termdock\config.toml` (profiles, workspaces). Later the sync sources go in `...\termdock\shared\`.
- Data: `%LOCALAPPDATA%\termdock\` holds `state.json` (recent workspaces), `logs/`, and later `backups/` and the history index.
- `TERMDOCK_HOME=<dir>` moves both under `<dir>\config` and `<dir>\data`. Use it to try things without touching the real config.

### The Adapter trait
An *adapter* is one small file per CLI that describes that tool to termdock: its command name, where it keeps settings and sessions, its official API-key env var, and its config-dir env var. Adapters describe tools; they never run or control them.
**Every tool-specific fact lives in that tool's adapter and nowhere else.** The rest of the code talks only to the trait. Rough shape, refine as needed:

```rust
pub trait Adapter {
    fn id(&self) -> ToolId;
    fn detect(&self, paths: &Paths) -> Option<Installed>;          // resolved binary + version
    fn launch_spec(&self, profile: &Profile) -> LaunchSpec;         // program, args, env, cwd
    fn render_instructions(&self, shared: &str) -> FileEdit;        // for sync
    fn render_mcp(&self, servers: &[McpServer]) -> FileEdit;        // for sync
    fn list_sessions(&self, paths: &Paths) -> Result<Vec<SessionMeta>>;
    fn resume_spec(&self, session: &SessionMeta) -> LaunchSpec;
    fn idle_hint(&self, screen: &vt100::Screen) -> bool;           // "waiting for input?"
}
```
Adding a CLI means adding one adapter file and registering it in `adapters::all()`. No other module should need to change.

### Threading model
No async runtime in v1. Each PTY session gets a reader thread that sends output bytes over a channel to the TUI thread. The TUI thread owns all state, feeds the bytes into that session's `vt100::Parser`, and redraws. Add tokio only when there is a concrete need.

## Tool facts

These are undocumented internals that change between releases. Keep them inside the adapters, and update this table when you verify something. ✅ means checked on this machine (Claude Code 2.1.345, Gemini CLI 0.32.1 (since updated itself to 0.73.0; rows not re-checked), Copilot CLI data dir present). ❓ means not verified yet.

| | Claude Code | GitHub Copilot CLI | Gemini CLI | Codex CLI (not installed) |
|---|---|---|---|---|
| Binary (Windows) | ✅ `~\.local\bin\claude.exe` (native) | ❓ `copilot` (not on PATH here; used through VS Code) | ✅ `%APPDATA%\npm\gemini.cmd` (npm shim) | ❓ `codex` |
| Instructions file | ✅ `CLAUDE.md` | ❓ `AGENTS.md`, `.github/copilot-instructions.md` | ✅ `GEMINI.md` | ❓ `AGENTS.md` |
| User settings | ✅ `~/.claude/settings.json` | ✅ `~/.copilot/settings.json`, `~/.copilot/config.json` (not plain JSON: may have comments) | ❓ `~/.gemini/settings.json` | ❓ `~/.codex/config.toml` |
| User MCP servers | ❓ `~/.claude.json` `mcpServers`; project `.mcp.json` | ❓ `~/.copilot/mcp-config.json` | ❓ `mcpServers` in settings.json | ❓ `[mcp_servers.<name>]` in config.toml |
| Config-dir override (profiles) | ❓ `CLAUDE_CONFIG_DIR` | ❓ unknown | ❓ unknown | ❓ `CODEX_HOME` |
| API-key env (refused in profiles, never stored) | ❓ `ANTHROPIC_API_KEY` | ❓ `GH_TOKEN` / `GITHUB_TOKEN` | ❓ `GEMINI_API_KEY` | ❓ `OPENAI_API_KEY` |
| Session files | ✅ `~/.claude/projects/<cwd with \ : / replaced by ->/<uuid>.jsonl` | ✅ `~/.copilot/session-state/<uuid>/events.jsonl` + `workspace.yaml`; also `~/.copilot/session-store.db` | ✅ `~/.gemini/projects.json` maps cwd -> slug; per-project data in `~/.gemini/tmp/<slug>/` (chat file layout ❓) | ❓ `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl` |
| Resume | ✅ `claude --resume <id>`, `-c` latest | ❓ `copilot --resume <id>`, `--continue` | ✅ `gemini --resume <latest\|index>`, `--list-sessions` (per project, by index, not id) | ❓ `codex resume <id>` |

Never open `session-store.db` (or any tool's database) for writing, and open it read-only only if the tool isn't holding a lock. Prefer the plain files.

Gemini resumes by *index within the current project*, not by a stable id. The Gemini adapter has to map termdock's session id to (project dir, index) and launch in that cwd.

## Rules

### Never damage the user's real tool configs
- `sync` is a dry run by default. It prints a diff and writes only with `--apply`.
- Before writing any tool file, copy it to `<data dir>/backups/<timestamp>/<tool>/`.
- Merge, never replace. Touch only what termdock owns:
  - Markdown: only the region between `<!-- termdock:begin -->` and `<!-- termdock:end -->`.
  - JSON: preserve unknown keys and key order (`serde_json` with the `preserve_order` feature).
  - TOML: preserve comments and order. Write with `toml_edit`, not `toml`.
- `history` is **read-only**. Never modify, move or lock session files.
- **Tests never touch the real home dir.** Every path comes from `Paths`, and tests build one on a `tempfile::TempDir`.

### No secrets
- termdock stores no secrets, so there is no keyring code and no secret type. Don't add one.
- `Profile::validate` refuses: env names in any adapter's `api_key_vars()` or containing TOKEN, SECRET, PASSWORD, AUTH, COOKIE, API_KEY and so on; values shaped like known tokens (`sk-`, `ghp_`, `github_pat_`, `AIza`, ...); and args such as `--api-key` / `--token=...`. Error messages show at most 4 characters of the offending text.
- Git remote URLs can carry credentials (`https://user:token@host/...`). Always pass them through `git::clean_remote` before showing or logging them.
- Never log env var values.

### Plain command output
- Color only when stdout is a terminal and `NO_COLOR` is unset (`term::color_enabled`). On Windows that also turns on ANSI processing for the console.
- Align columns by display width (`unicode-width`), not `chars().count()`: emoji take two cells.
- A closed stdout (`termdock ws list | head`) exits quietly with 0 (panic hook in `main.rs`).

### Windows process spawning
- Resolve executables with the `which` crate, which honors PATHEXT. Plain `Command::new("gemini")` won't find `gemini.cmd`.
- npm-installed CLIs are `.cmd`/`.bat` shims. Run them through `cmd.exe /d /c` and escape args carefully (Rust CVE-2024-24576, "BatBadBut"). Where practical, resolve the shim to `node <script.js>` and run that directly instead.
- ConPTY needs Windows 10 1809+. Pass terminal resizes on to every PTY.

### TUI
- While the TUI is active, nothing but ratatui writes to stdout/stderr. Logs go to a file through `tracing` + `tracing-appender`.
- Always restore the terminal (raw mode off, leave the alternate screen) on normal exit **and on panic**. Install a panic hook.
- Keys pass through to the focused session by default. The prefix key (default **Ctrl+]**, `[tui] prefix` in config.toml) makes the next key a termdock command. Ctrl+A/Ctrl+B are taken by shells and Claude Code, and VS Code's terminal grabs Ctrl+Q on Windows. Pressing the prefix twice sends it to the session.
- The only bytes termdock writes to a session on its own are standard terminal answers to the program's queries (cursor position `CSI 6n`, status `CSI 5n`, device attributes `CSI c` / `CSI > c`), in `pty::Responder`. portable-pty creates the ConPTY with `PSEUDOCONSOLE_INHERIT_CURSOR`, so Windows waits for the cursor-position answer before the program starts. Never add anything else that writes to a session unprompted.
- Windows delivers a paste as a burst of key events (crossterm reads console input records), so `app::paste_text` treats a burst of plain keys containing Enter as one paste, sent bracketed when the program asked for bracketed paste (ESC is stripped from the body).
- The vt100 screen is drawn by `render::draw_screen` (our own; `tui-term` isn't used, to avoid coupling vt100 and ratatui versions).
- Background tabs never redraw unless their badge changes. Redraws are capped at ~60 fps, and git status runs on a background thread.
- "Waiting for input" detection is a heuristic in `tui/activity.rs`: new output you haven't seen, then quiet for 1.5 s, or a BEL. Keep it in one place so it can be tuned. An adapter `idle_hint` can be added later.
- Tests: `render.rs` snapshot tests (insta, `src/tui/snapshots/`) for frames; `tests/tui_e2e.rs` runs the real binary in a PTY, creates a workspace, opens a shell tab, runs `echo`, and quits. Run it with `-- --nocapture` to see the screens.

### Parsing session files
The formats are undocumented and change. Parse line by line, skip lines that fail (log them at `debug`), and keep going. One bad file must never fail the whole index. Test against fixtures in `tests/fixtures/<tool>/`, and scrub them of real content first.

### Code style
- `anyhow::Result` in `main.rs`/CLI glue; `thiserror` error enums in library modules.
- No `unwrap()`/`expect()` outside tests, except for impossible states, with a comment saying why.
- Prefer std and small crates. Ask before adding a heavy dependency.
- Snapshot-test rendered output (sync diffs, TUI frames via ratatui's `TestBackend`) with `insta`.

## Key crates

`clap` (derive), `serde`, `serde_json` (preserve_order), `toml`, `toml_edit`, `directories`, `anyhow`, `thiserror`, `which`, `ctrlc`, `unicode-width`, `windows-sys` (console mode only), `portable-pty`, `vt100`, `ratatui`, `crossterm`, `tracing`, `tracing-subscriber`, `tracing-appender`. Dev: `tempfile`, `insta`. Later, if history search gets slow: `rusqlite` (bundled, FTS5).

## Milestones

Build these in order. Each one is usable on its own. Terminal management is the main goal, so the TUI comes right after the launcher it's built on.

- **M0 Scaffold** (done): cargo project, clap skeleton, `Paths`, file logging, and `termdock doctor` (lists detected CLIs, versions, config and session paths; also verifies the ❓ rows above).
- **M1 Launcher + profiles** (done): termdock `config.toml`, `profile add/list/show/rm`, `termdock run <tool> --profile P`. No secrets.
- **M1.5 Workspaces** (done): `termdock ws ...` with built-in or custom icons in the workspace color, recent-first order, and repository + branch in `ws list` / `ws show`.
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
  - **[+ New workspace] button** at the top of the sidebar: click it (mouse) or press the hotkey. It asks for name, folder (default: current), icon and color, then saves it the same way `termdock ws add` does.
  - **Bottom-right**: git status of the active tab's folder (`git::GitStatus` display), refreshed every few seconds on a background thread, never blocking the UI thread.
  - Tab titles use the workspace's icon and color.
- **M3 Session history**: adapters list sessions into a common `SessionMeta` (tool, project dir, started/updated, title or first prompt, id), plus `history <query>`, `resume <id>`, and a TUI history panel that opens a resumed session in a new tab. Start with an in-memory scan.
- **M4 Config sync**: `shared/instructions.md` + `shared/mcp.toml` written to each tool, with diff / backup / `--apply`.
