# termdock desktop UI

The window of `termdock-app`: workspaces on the left, sessions as tabs, git
status bottom-right, and the real terminals inside (xterm.js). Plain HTML,
CSS and JavaScript served by Tauri from this folder. There is no bundler and
no npm step. Our files are ES modules; xterm.js is vendored as UMD globals
(`Terminal`, `FitAddon.FitAddon`, `WebglAddon.WebglAddon`,
`Unicode11Addon.Unicode11Addon`).

## Hard rules

These come from the project's CLAUDE.md and are not optional.

- **Never type into a session.** The only bytes sent to `api.write` /
  `api.writeBytes` come from xterm.js's `onData` / `onBinary`: keys the user
  pressed, the user's pastes, and xterm.js's own standard answers to terminal
  queries. No auto-prompts, no macros, no "send command" buttons.
- **No network.** No external URLs, CDNs, web fonts or images. The CSP is
  `script-src 'self'; style-src 'self' 'unsafe-inline'`, so no inline
  `<script>` and no `onclick=` attributes. Use `addEventListener`.
- **No secrets.** Don't add any field or setting for keys, tokens or passwords.
- **Untrusted text.** Workspace names, folders, profile names and program
  titles come from files and programs. Build DOM with `textContent` /
  `createElement`, never `innerHTML` with interpolated data.

## Files

| File | Owner | What |
|---|---|---|
| `index.html` | done | DOM skeleton below, script tags |
| `api.js` | done | every backend call (`import { api } from './api.js'`) |
| `style.css` | agent A | all styles |
| `dialogs.js` | agent A | menus, confirm, the workspace form |
| `terminals.js` | agent B | `TerminalSession`: one xterm + one backend session |
| `app.js` | agent C | state, sidebar, tabs, status bar, shortcuts, wiring |
| `titlebar.js` | done | the window's own title bar: drag, sidebar toggle, min / max / close, title |

## Backend data (from `api.js`)

`api.overview()` resolves to:

```js
{
  workspaces: [{ name, dir, icon, symbol, color, hex, used, exists }],
  //   icon: as saved (built-in name like "star", or custom text) or null
  //   symbol: what to draw ("★", "AP", "🧪") or null
  //   color: as saved ("blue" or "#a855f7") or null; hex: "#3b82f6" or null
  //   used: "now" | "5m" | "3h" | "2d" | "" (never); exists: folder exists
  //   Already ordered most recently used first.
  tools: [{ id: "claude"|"copilot"|"gemini"|"codex", name: "Claude Code", installed }],
  profiles: [{ name: "work", tool: "claude", installed }],
  shell: "cmd.exe",                 // file name of the shell for shell tabs
  startDir: "C:\\Users\\me",        // default folder for new things
  icons: [{ name: "star", value: "★" }, ...],     // built-in icons
  colors: [{ name: "blue", value: "#3b82f6" }, ...], // named colors
  configFile: "C:\\...\\config.toml",
  configError: null | "message",    // config.toml couldn't be read
  windowsBuild: 26300 | null,
}
```

- `launch` values: `{ kind: 'shell' }` or `{ kind: 'tool', tool: 'claude', profile: null | 'work' }`.
- `api.gitStatus(dir)`: `{ repo: "github.com/me/shop (api)", status: "main ^1 ~2 ?1", tone: "good"|"warn"|"bad" }` or `null`.
- Errors from `invoke` are plain strings, ready to show to the user.
- Events: `api.onSessionExit(({ id, code }) => …)`, `api.onConfirmQuit((running) => …)`.

## DOM skeleton (index.html)

```
body                     .sidebar-hidden hides the sidebar; titlebar.js sets .maximized and
                         .window-inactive (dims the title bar while another window is active)
  #app                   grid: columns [sidebar 248px | main 1fr], rows [34px title | 1fr | 26px status]
    header#titlebar.titlebar   (data-tauri-drag-region: drag moves the window, double-click maximizes)
      .titlebar-brand > img.titlebar-icon, .titlebar-app "termdock"
      #titlebar-title.titlebar-title   the active tab and its folder (setContextTitle)
      .titlebar-actions > button#toggle-sidebar.titlebar-button
      .window-controls > button#win-min, button#win-max, button#win-close (.window-control)
    aside#sidebar
      .sidebar-head > .sidebar-title "Workspaces", #ws-count.count
      button#new-workspace.new-workspace "+ New workspace"
      ul#workspace-list.workspace-list (role=listbox, tabindex=0)
    main#main            flex column
      #tabbar.tabbar > #tabs.tabs (role=tablist), button#new-tab.icon-button "+"
      #terminal-host.terminal-host   position: relative; flex: 1; overflow hidden
        #welcome.welcome (h1, p#welcome-text, p.welcome-keys with <kbd>, p.welcome-note)
        …one .terminal-pane per tab, appended by app.js
    footer#statusbar.statusbar > #status-left.status-left, #status-right.status-right
  #overlay-root          dialogs.js renders menus and dialogs here
```

### Elements app.js builds (style.css must style them)

Sidebar item:

```html
<li class="workspace-item [selected] [missing]" data-name="api" role="option" aria-selected="true|false"
    style="--ws-color:#3b82f6" title="D:\code\api">
  <span class="ws-icon">★</span>          <!-- empty span when there's no icon -->
  <span class="ws-name">api</span>
  <span class="ws-used">2h</span>
  <button class="ws-more icon-button" title="Edit or remove">⋯</button>
</li>
```

`--ws-color` colors `.ws-icon` and `.ws-name` (fall back to `--text` when unset). `selected` = keyboard/mouse
selection (highlight row). `missing` = folder gone (dimmed, name struck through). `.ws-more` shows on hover or
when selected.

Tab:

```html
<div class="tab [active] [exited]" role="tab" data-id="3" style="--ws-color:#3b82f6" title="D:\code\api">
  <span class="tab-icon">★</span>         <!-- omitted when there's no icon -->
  <span class="tab-title">api: claude</span>
  <span class="tab-badge [busy|waiting|exited]"></span>   <!-- text: "" | "…" | "●" | "✕" -->
  <button class="tab-close icon-button" title="Close (Ctrl+Shift+W)">×</button>
</div>
```

The active tab looks raised (background `--bg`, joined to the terminal below) with a 2px top border in
`--ws-color` (or `--accent`). `waiting` badge: amber, `busy`: dim, `exited`: red.

Status bar:

- left: hints (dim text with `<kbd>`), or `<span class="status-message tone-good|tone-warn|tone-bad|tone-info">`.
- right: `<span class="git-repo">shop (api)</span> <span class="git-status tone-good|tone-warn|tone-bad">main ^1 ~2</span>`,
  or `<span class="git-none">not a git repository</span>`.

Terminal pane (terminals.js fills it): `<div class="terminal-pane" hidden>` placed `position:absolute; inset:0`
inside `#terminal-host` with padding `6px 4px 4px 10px` and background `--bg`. Inside: an `.xterm-mount` div
(flex 1) and, after exit, an `.exit-bar` at the bottom: text + `button.primary` "Restart" + `button` "Close tab".

## Theme (CSS custom properties on :root)

```
--bg #16181d  (main, terminal)     --panel #1b1e24 (sidebar, tab bar, status bar)
--panel-2 #23272f (hover)          --border #2a2f38
--text #d7dae0  --text-dim #8b919c --accent #2dd4bf (teal)  --accent-2 #f59e0b (amber)
--good #22c55e  --warn #eab308  --bad #ef4444  --info #38bdf8
UI font: "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif; 13px
Mono font: "Cascadia Mono", "Cascadia Code", Consolas, "Courier New", monospace
```

## dialogs.js (agent A)

```js
export function showMenu({ anchor, title, subtitle, items }) // → Promise<value | null>
//   anchor: an Element (menu opens below it, or beside it for sidebar items; kept on screen)
//           or { x, y } client coordinates.
//   items: [{ label, detail?, icon?: { symbol, hex? }, disabled?, value, separatorBefore? }]
//   ↑/↓ move (skipping disabled), Enter picks, 1-9 pick the Nth item, Esc or a click outside → null.
//   Shows the item number (1-9) faintly at the left; `detail` dim at the right.

export function confirmDialog({ title, message, confirmLabel = 'OK', cancelLabel = 'Cancel', danger = false })
// → Promise<boolean>. Enter confirms, Esc cancels. danger: red confirm button, Cancel focused.

export function workspaceDialog({ overview, existing = null, defaultDir = '', pickFolder, save })
// → Promise<boolean> (true when saved).
//   pickFolder(start) → Promise<string | null>
//   save({ original, name, dir, icon, color }) → Promise<void>; rejects with an error string, which the
//   dialog shows (and stays open). original = existing?.name ?? null.
//   Title "New workspace" / "Edit workspace". Fields:
//     Name (hint: letters, digits, - and _), Folder (text + "Browse…"), Icon, Color, live Preview.
//     Icon: "None" + a grid of overview.icons (each drawn in the chosen color, tooltip = name) + a
//           "Custom" text box (1-8 characters, e.g. AP or an emoji). Built-ins are saved by name ("star").
//     Color: "None" + swatches of overview.colors (tooltip = name) + a custom "#RRGGBB" box with a native
//           <input type="color">. Named colors are saved by name ("blue"), custom ones as "#rrggbb".
//     Preview: the icon symbol and the name, in the color, like the sidebar shows it.
//   Editing pre-fills from `existing` (icon may be a built-in name or custom text; color a name or #hex).
//   Enter in a text field saves; Esc cancels. Save is disabled while Name or Folder is empty.

export function isDialogOpen() // → boolean; app.js ignores its shortcuts while true.
```

All of them render into `#overlay-root`, trap focus while open, and give focus back to the element that had it
before (often a terminal) when they close.

## terminals.js (agent B)

```js
export class TerminalSession {
  constructor({ api, pane, dir, workspace, launch, fontSize, windowsBuild, onExit, onCloseRequest, onTitle })
  async start()          // creates xterm in `pane` (once), fits, calls api.openSession. Throws Error(message).
                         // The pane must be visible (app.js calls show() first).
  show(); hide()         // pane.hidden = false/true; show() fits and focuses
  focus()
  fit()                  // fit to the pane; sends api.resize when rows/cols changed
  setFontSize(px)
  async restart()        // after exit: clear the screen, start the same launch again
  close()                // api.close(id) and dispose xterm; safe to call twice
  handleExit(code)       // app.js calls this on the session-exit event
  get sessionId()        // backend id, null before start
  get exitCode()         // null while running
  get running()
  get title()            // last title the program set (OSC 0/2), or ''
  activity(now)          // 'seen' | 'busy' | 'waiting'
  markSeen(now)
}
```

- xterm options: the mono font stack, `fontSize`, `lineHeight: 1.1`, `cursorBlink: true`,
  `scrollback: 10000`, `allowProposedApi: true`, a dark theme with `background` = `--bg` (#16181d) and a full
  16-color palette, and `windowsPty: { backend: 'conpty', buildNumber: windowsBuild }` when `windowsBuild` is set.
- Addons: Fit; Unicode11 (`term.unicode.activeVersion = '11'`); WebGL inside try/catch, disposed on
  context loss (xterm then uses its DOM renderer).
- `onData` → `api.write(id, data)`; `onBinary` → `api.writeBytes(id, bytes)`. Nothing else is ever written.
- Output: `api.openSession({ …, onOutput })` → `term.write(bytes)`, and record the time.
- Keys (`attachCustomKeyEventHandler`, keydown only): Ctrl+C **with a selection** → copy, clear the selection,
  don't send. Ctrl+Shift+C → copy. Ctrl+V and Ctrl+Shift+V → return false without preventDefault, so the
  browser's own paste reaches xterm's textarea and xterm pastes (bracketed when the program asked for it).
  Everything else → true. app.js handles its shortcuts in a capture-phase listener before xterm sees them.
- Right-click in the pane: preventDefault; with a selection, copy and clear it.
- Copy: `navigator.clipboard.writeText`, falling back to `document.execCommand('copy')` with a temporary textarea.
- After exit: show `.exit-bar` ("Process exited with code N" + Restart + Close tab). Restart → `restart()`;
  Close tab → `onCloseRequest()`. Enter in the terminal restarts; other input is ignored. Call `onExit(code)`.
- Activity (keep these numbers here, one place): `QUIET_MS = 1500`. A bell not yet seen → `waiting`.
  Output newer than the last `markSeen` → `busy` if it came in the last `QUIET_MS`, else `waiting`.
  Otherwise `seen`.
- `fit()` only when the pane is visible; skip if the proposed size is unchanged.

## app.js (agent C)

- State: `overview`, `tabs` (`{ tabId, session, target: { dir, workspace, name, symbol, hex }, launch, pane }`),
  active index, selected workspace name, font size (localStorage `termdock.fontSize`, default 14, 9-28),
  sidebar hidden (localStorage `termdock.sidebarHidden`).
- Start: `api.resetSessions()`, load the overview, render, wire events. Show `configError` in the status bar.
  Welcome (`#welcome`) visible only with no tabs; `#welcome-text` says to create a workspace when there are none.
- Sidebar: renders `overview.workspaces` as specified above, count in `#ws-count`. Click a workspace → select it and
  open the **Open menu** anchored to it: "Shell" (detail = `overview.shell`), each tool (disabled with detail
  "not installed" when missing), then each profile ("Claude Code · profile work"). Picking opens a tab there.
  Double-click → open a shell right away. `⋯` button or right-click → menu: Open…, Edit…, Remove… (confirm, danger:
  "Remove workspace api? The folder itself is not touched."). Keyboard on the list: ↑/↓ select, Enter open menu,
  F2 edit, Delete remove.
- "+ New workspace" (and Ctrl+Shift+N) → `workspaceDialog` with `defaultDir` = the active tab's folder or
  `overview.startDir`. After saving: reload the overview, select the new workspace, status message.
- Tabs: render the tab bar; click → activate; middle-click or × → close (`confirmDialog` "End api: claude? It's
  still running." when running). Title: `<target.name>: <shell | claude | claude:work>`; tooltip: the folder.
- "+" in the tab bar (and Ctrl+Shift+T) → menu: "Choose a folder…" (→ `api.pickFolder(startDir)`), then each
  workspace (with icon) → then the Open menu for that folder.
- Opening a tab: create `.terminal-pane`, append to `#terminal-host`, `new TerminalSession`, activate it (show),
  `await start()`. On failure remove the tab and show the error in the status bar (tone bad).
- Status bar left: a message for 6 s, otherwise hints: "Ctrl+Shift+T new session · Ctrl+Tab next tab ·
  Ctrl+Shift+W close · Ctrl+Shift+N new workspace · Ctrl+= / Ctrl+- text size".
  Right: git for the active tab's folder (or the selected workspace with no tab), polled every 3 s,
  one request at a time, stale answers ignored.
- Every 500 ms: re-render tab badges; if `document.hasFocus()`, `markSeen` the active tab.
- Shortcuts (window `keydown`, **capture** phase; skipped while `isDialogOpen()`): Ctrl+Shift+T, Ctrl+Shift+W,
  Ctrl+Tab / Ctrl+Shift+Tab, Ctrl+PageDown / Ctrl+PageUp (next/previous), Ctrl+1…9, Ctrl+Shift+N,
  Ctrl+Shift+B (toggle sidebar), Ctrl+= / Ctrl+- / Ctrl+0 (text size, all tabs). F5, Ctrl+R and Ctrl+Shift+R
  outside a terminal → preventDefault (no page reload). Handled keys: preventDefault + stopPropagation.
- Re-fit the active terminal on window resize (ResizeObserver on `#terminal-host`, debounced) and when the
  sidebar is toggled.
- Refresh the overview on window focus and every 30 s.
- Session exits: `api.onSessionExit` → the tab's `session.handleExit(code)`.
- Window close with running sessions: `api.onConfirmQuit(n)` → `confirmDialog` (danger) → `api.quit()`.
- Disable the browser's context menu everywhere except text inputs.
