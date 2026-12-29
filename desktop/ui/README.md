# CLI Workspaces desktop UI

The window of `cliws-app`: workspaces on the left, sessions as tabs, git
status bottom-right, the review panel on the right, and the real terminals
inside (xterm.js). Plain HTML,
CSS and JavaScript served by Tauri from this folder. There is no bundler and
no npm step. Our files are ES modules; xterm.js is vendored as UMD globals
(`Terminal`, `FitAddon.FitAddon`, `WebglAddon.WebglAddon`,
`Unicode11Addon.Unicode11Addon`, `SearchAddon.SearchAddon`).

## Hard rules

These come from the project's CLAUDE.md and are not optional.

- **Never type into a session.** The only bytes sent to `api.write` /
  `api.writeBytes` come from xterm.js's `onData` / `onBinary`: keys the user
  pressed, the user's pastes, and xterm.js's own standard answers to terminal
  queries. No auto-prompts, no macros, no "send command" buttons. "Copy
  review" only fills the clipboard.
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
| `theme.css` | done | the design tokens: every color, size and radius, for dark and for light (see Theme). Other files take theirs from it |
| `style.css` | done | the styles of the frame, menus and dialogs, all from those tokens |
| `theme.js` | done | which theme is on: `themeChoice()`, `theme()`, `setTheme(choice, { remember })`, `onTheme(fn)`. Loaded before anything is drawn |
| `actions.js` | done | `ACTIONS`: everything the window can do, with its name, key and icon, in one list (see app.js). `keyCaps('Ctrl+Shift+T')` |
| `shortcuts.js` | done | `shortcutsDialog`: the list of keys (Ctrl+Shift+/), made from `actions.js` |
| `startscreen.js` | done | `createStartScreen`: the workspaces used last and what to do next, while no tab is open |
| `sidebarwidth.js` | done | `initSidebarWidth`: the sidebar's edge, to drag or to move with the arrow keys |
| `dialogs.js` | done | menus, confirm, and what every dialog needs: the stack of overlays, the focus rules, fields |
| `forms.js` | done | the bigger forms: a workspace, a sidebar folder, a worktree, Settings |
| `commands.js` | done | `createCommandList`: the saved commands in the workspace form, a row each (see forms.js) |
| `terminals.js` | done | `TerminalSession`: one xterm + one backend session |
| `app.js` | done | the overview, the menus of what to run, Settings, shortcuts, and the wiring between the others |
| `tabs.js` | done | `createTabs`: the session tabs and their panes: layouts, names, badges, opening, closing and bringing back (see below) |
| `launches.js` | done | what can run in a pane and where: `launchItems` (the Open menu), `launchLabel`, `workspaceTarget`, `folderTarget`, … No state |
| `sidebar.js` | done | `createSidebar`: the tree of workspaces and folders with the open tabs in it, its search, the recent folders, and the menus and forms that change them (see below) |
| `statusbar.js` | done | `createStatusBar`: how many sessions there are and wait, messages, the git status (see below) |
| `review.js`, `review.css` | done | the review panel: frame, Changes view, commit box, worktrees (see below) |
| `history.js` | done | its History view: the commit graph (SVG) and one commit's changes |
| `diffview.js` | done | `DiffView`: one file's lines, choosing lines, writing and showing comments |
| `comments.js` | done | `CommentStore`, finding a comment's lines again, the "Copy review" text. No DOM |
| `parts.js` | done | what the modules share, so look here before writing a helper: `el`, `button`, `iconButton`, `errorText` (what went wrong, to show), `suggestWorkspaceName`, `folderName`, `cssColor` (only a well-formed color), `setText` (only when it changed), `readStorage` / `writeStorage`, `plural`, `sizeText`, `fileRow`, `listKeys`, `wheelSideways` (the mouse wheel scrolls a row such as the tab bar), `steady`. A list that redraws by itself does it through `steady`, or a click on a row being replaced is lost |
| `focus.js` | done | `askFocus`: whether something that had to wait (a file, a program that starts) may still take the focus. Without it, keys meant for elsewhere land in a file or a session |
| `gitmenu.js` | done | `createGitMenu`: the branch list, the ⋯ menu, the menus of Commit and of a commit, with the questions they ask |
| `prompts.js` | done | `pickDialog` (pick from a list by typing: `items` it filters by label, `find` for one that answers at once and can change while it's open, `search` for one that is asked elsewhere, with `toggle` for a switch), `promptDialog` (a line or two of text), `choiceDialog` (a few buttons, or only Close) |
| `jump.js` | done | `createJump`: the jump box (Ctrl+Shift+P), one list of tabs, workspaces, recent folders, the active tab's files and actions (see below) |
| `matching.js` | done | `searchWords`, `matchesWords`, `startsWords`, `markedSpan`: finding names by typed words, ignoring case and accents, and marking what matched. The sidebar's search and the jump box share it. No state |
| `resume.js` | done | `pickSavedSession`: Resume…, the list of what the CLIs saved, and the question before one that may still be running |
| `stashes.js` | done | `StashList`: the stashes under the changes, and the files of the open one |
| `links.js` | done | `resolvePath`: what a path written in a file means |
| `outputlinks.js` | done | `OutputLinks`: the links in a terminal's output while Ctrl is held (see terminals.js). `ctrlHeld(event)` |
| `webaddress.js` | done | `showWebAddress`: the menu of a web address in the output or a PDF, with all of it, to open or copy |
| `sync.js` | done | `configSyncDialog`: Config sync…, what each CLI would get from the shared files, and Apply (see below) |
| `findbar.js` | done | `FindBar`: finds in one terminal's output (Ctrl+Shift+F; see terminals.js) |
| `titlebar.js` | done | the window's own title bar: drag, sidebar toggle, min / max / close, title |
| `attention.js` | done | `createAttention`: what the taskbar button is told about waiting sessions, how many tabs and when to flash. `nextWaiting`: the pane Ctrl+Shift+A goes to. No DOM |
| `news.js` | done | `hasNews(seen, now, asides)`: whether a screen has a line the user hasn't seen. No DOM |
| `icons.js` | done | `icon(name, className)`: small line SVGs, one drawn like the other (16 x 16, 1.3 px lines), built with DOM calls |
| `lasttabs.js` | done | `createLastTabs`: remembers the open tabs, and offers those of last time on the start screen; brings back closed ones (see below) |
| `tooltip.js` | done | `initTooltips()`, `setTip(node, text)`: the window's own tooltips for every `title` (see below) |

## Backend data (from `api.js`)

`api.overview()` resolves to:

```js
{
  workspaces: [{ name, dir, folder, icon, symbol, color, hex, used, exists, layout, panes, hasLayout,
                 commands }],
  //   folder: the sidebar folder it's in ('work/clients') or null (top level)
  //   icon: as saved (built-in name like "star", or custom text) or null
  //   symbol: what to draw ("★", "AP", "🧪") or null
  //   color: as saved ("blue" or "#a855f7") or null; hex: "#3b82f6" or null
  //   used: "now" | "5m" | "3h" | "2d" | "" (never); exists: folder exists
  //   layout: 'single' | 'columns' | 'rows' | 'main-side' | 'grid' ('single' when none is saved)
  //   panes: one launch per pane of that layout (shells where nothing is saved); hasLayout: one is saved
  //   commands: the saved commands, [{ name: 'dev', value: 'npm run dev' }]
  //   Already ordered most recently used first.
  folders: [{ path, name, parent, depth, color, hex, count }],   // parents before children
  //   path 'work/clients', name 'clients', parent 'work' | null; color: its own as saved or null;
  //   hex: what it's drawn in (own, a parent's, or the default folder color) or null; count: workspaces
  //   in it, nested ones included. Folders are config-only groups, never folders on disk.
  tree: [{ kind: 'folder', path, depth } | { kind: 'workspace', name, depth }],  // sidebar order, all open
  recentDirs: [{ dir, name, used, exists }],   // folders opened without a workspace, newest first
  appearance: { folderColor, folderHex, backdrop: 'none'|'mica'|'acrylic', opacity, minOpacity,
                defaultOpacity, mica, acrylic },  // mica / acrylic: whether this Windows can show them
  tools: [{ id: "claude"|"copilot"|"gemini"|"codex", name: "Claude Code", installed }],
  asides: ["※ recap:"],            // how the notes start that a tool writes by itself (`Adapter::asides`)
  profiles: [{ name: "work", tool: "claude", installed }],
  shell: "cmd.exe",                 // file name of the shell for shell tabs
  startDir: "C:\\Users\\me",        // default folder for new things
  icons: [{ name: "star", value: "★" }, ...],     // built-in icons
  colors: [{ name: "blue", value: "#3b82f6" }, ...], // named colors
  configFile: "C:\\...\\config.toml",
  configError: null | "message",    // config.toml couldn't be read
  windowsBuild: 26300 | null,
  layouts: [{ id: 'single', name: '1 pane', panes: 1 }, { id: 'columns', … }, …], // in menu order
}
```

- `launch` values: `{ kind: 'shell' }`, `{ kind: 'tool', tool: 'claude', profile: null | 'work' }` or
  `{ kind: 'command', name: 'dev' }` (one of the workspace's `commands`; the backend looks its line up). A tool's with
  `resume: '<id>'` too goes on with that saved session of it, also on every restart. It's only ever in a pane: a
  saved layout and a remembered tab keep the CLI and its profile, never the id (`savedLaunch`).
- `api.readSavedSessions()` reads the CLIs' files when the list opens; `api.savedSessions(query, dir | null, tool | null)` →
  `{ items: [{ tool, label, id, title, dir, used }], more }`; `api.checkSavedSession(tool, label, id)` →
  `{ launch, dir, mayBeRunning }`, or rejects with what is missing. `label` is `claude`, or with the profile it belongs
  to, `claude:work`: a copy with the same id can be in another profile's config directory, and that is another account.
  `launch` has that profile; add `resume` to it. Shared by several profiles it's refused, with a command for each.
  A title is untrusted text, and never goes into localStorage, a tab's name or a message that is kept.
- `api.gitStatus(dir)`: `{ repo: "github.com/me/shop (api)", branch: "main" | null, commit: "4f2a9c8" | null,
  hasUpstream, ahead, behind, staged, modified, untracked, conflicted, status: "main ^1 ~2 ?1",
  tone: "good"|"warn"|"bad" }` or `null` outside a repository. `branch` is null when HEAD is detached.
- `api.gitChanges / gitChangesSince / gitBases / gitDiff / gitHistory / gitCommitDetail / gitWorktrees /
  worktreeFiles` read;
  `gitStage / gitUnstage / gitDiscard / gitCommit / gitPush / gitPull / gitFetch / addWorktree / removeWorktree`
  change something, so they're called only from their button's click. Shapes: `api.js` and `src/git/`.
  The same goes for branches, stash, merging, tags and remotes; those that only read are `gitBranches`,
  `gitStashes`, `gitStashFiles` and `gitRebaseRewrites`.
- `api.about()`: `{ version: "0.2.0", commit: "15a8575" | "15a8575-dirty" | "" }`.
- `api.saveWorkspace({ original, name, dir, folder, icon, color, layout, panes, commands = [], removeCommands = [] })`:
  `layout` null keeps the saved layout; 'single' with one shell means "no layout". `folder` is always sent (null: top
  level). `commands` ([{ name, value }]) are added or changed, `removeCommands` (names) go, the others stay.
- `api.checkCommands(commands)` → for each of them `{ name, line }`: what is wrong with that field, or null. The rules
  are in `src/config.rs`; a refused line is shown only in the field it was typed in, and never logged or kept.
- `api.moveWorkspace(name, folder)`; `api.saveFolder({ original, path, color })` → the saved path (create, or
  rename / move + recolor); `api.removeFolder(path)` → `{ workspaces, folders, into }` (contents move up).
- `api.forgetDir(dir)`: drop a folder from `recentDirs`. The backend records a folder there whenever a session
  starts without a workspace.
- `api.rememberedTabs()`, `api.rememberTabs(tabs)`: the window's tabs in `state.json`, as `RememberedTab` in
  `src/tabs.rs`. `api.returningTabs(tabs)`: what can come back of them now; it opens and starts nothing.
- `api.previewBackdrop(backdrop)` shows a backdrop without saving; `api.saveAppearance({ folderColor, backdrop,
  opacity })` saves `[appearance]` and shows the backdrop. `api.windowTheme(light)`: Mica, Acrylic and the window's own
  background follow the page's theme.
- `api.showWaiting(tabs, flash)`: the taskbar button's number (0: none), and whether it flashes now. Only ever a
  number and a yes or no.
- Errors from `invoke` are plain strings, ready to show to the user.
- Events: `api.onSessionExit(({ id, code }) => …)`, `api.onConfirmQuit((running) => …)`, `api.onLinkRefused((address) => …)`.

## DOM skeleton (index.html)

```
body                     .sidebar-hidden hides the sidebar; titlebar.js sets .maximized and
                         .window-inactive (dims the title bar while another window is active)
  #app                   grid: columns [sidebar --side-width | main 1fr], rows [title | 1fr | status]
    header#titlebar.titlebar   (data-tauri-drag-region: drag moves the window, double-click maximizes)
      .titlebar-brand > img.titlebar-icon, #app-name (its tooltip: the version), button#toggle-sidebar.titlebar-button
      button#command-center.command-center   opens the jump box; it says where the user is
        #titlebar-title.titlebar-title   the active tab's workspace and folder (setContextTitle)
      .titlebar-end > button#toggle-files, button#toggle-review (> #review-count), button#open-settings (.titlebar-button),
                      .window-controls > button#win-min, button#win-max, button#win-close (.window-control)
    aside#sidebar        its .sidebar-divider (sidebarwidth.js) is the edge to drag
      button#new-workspace.new-workspace "New workspace"
      #sidebar-search.sidebar-search (role=search) > svg.search-svg (added by sidebar.js),
                      input#ws-search.ws-search (type=search), button#ws-search-clear.ws-search-clear [hidden]
      .sidebar-head > .sidebar-title "Workspaces", #ws-count.count,
                      .sidebar-tools > button#new-folder, button#open-folder (.icon-button.sidebar-tool)
      p#ws-search-empty.search-empty [hidden]   "No workspace or folder matches …"
      ul#workspace-list.workspace-list (role=tree, tabindex=0)
      section#recent-section.recent-section [hidden] [.closed]
        button#recent-toggle.recent-toggle > .recent-chevron, .sidebar-title "Recent folders"
        ul#recent-list.recent-list > li.recent-item (data-dir; icon, .recent-name, .ws-used, .ws-more)
    main#main            flex column
      #tabbar.tabbar > #tabs.tabs (role=tablist), button#new-tab.icon-button, button#tab-layout.icon-button
      #terminal-host.terminal-host   position: relative; flex: 1; overflow hidden
        #welcome.welcome (h1, p#welcome-text, section#last-tabs.last-tabs [hidden], #welcome-columns (startscreen.js),
                          p.welcome-note with #welcome-version)
        …one .terminal-pane per tab, appended by tabs.js
    aside#review.review [hidden] [.wide]   filled by review.js; body.review-open gives it a grid column
    footer#statusbar.statusbar > #status-sessions "4 sessions, 1 working", button#status-waiting.status-waiting [hidden],
                       #status-left.status-left (messages), #status-right.status-right (git), button#show-shortcuts
  #overlay-root          dialogs.js renders menus and dialogs here
  div#tooltip.tooltip    tooltip.js adds it: the tooltip of the hovered item (role=tooltip, above everything)
```

### Elements the modules build (style.css must style them)

Sidebar items (a flat list in tree order, indented by `--depth`; both are draggable):

```html
<li class="folder-item [collapsed] [selected] [drop-target]" data-kind="folder" data-folder="work/clients"
    role="treeitem" aria-level="2" aria-expanded="true|false" style="--depth:1; --folder-color:#3b82f6">
  <span class="folder-chevron"><svg class="chevron-svg"/></span>
  <span class="folder-icon"><svg class="folder-svg"/></span>   <!-- open or closed folder -->
  <span class="folder-name">clients</span>
  <span class="tab-badge [waiting]"></span>   <!-- "●" while the folder is closed and a workspace in it has a waiting tab -->
  <span class="folder-count">3</span>
  <button class="ws-more icon-button">⋯</button>
</li>
<li class="workspace-item [selected] [missing]" data-kind="workspace" data-name="api" role="treeitem"
    aria-level="1" aria-selected="true|false" style="--depth:0; --ws-color:#3b82f6" title="D:\code\api">
  <span class="ws-icon">★</span>          <!-- empty span when there's no icon -->
  <span class="ws-name">api</span>
  <span class="tab-badge [waiting]"></span>   <!-- "●" while searching, when one of its tabs is waiting: their rows have it -->
  <span class="ws-used">2h</span>
  <button class="ws-more icon-button" title="Edit or remove">⋯</button>
</li>
```

Under a workspace (or a recent folder), a row for each of its open tabs. Not while searching.

```html
<li class="session-item [selected]" data-kind="session" data-id="3" data-workspace="api" role="treeitem"
    aria-current="true"?  style="--depth:0; --ws-color:#3b82f6">   <!-- aria-current: the tab in front -->
  <span class="tab-badge [busy|waiting|exited]"></span>
  <span class="session-name">✳ Fix the login test</span>
  <span class="session-panes">2 panes</span>      <!-- empty for one pane -->
  <button class="session-close icon-button">×</button>
</li>
```

`--ws-color` colors `.ws-icon` only: names are all in `--text`, so what stands out is what waits. `selected` = keyboard/mouse
selection (highlight row). `missing` = folder gone (dimmed, name struck through). `.ws-more` shows on hover or
when selected.

Tab:

```html
<div class="tab [active] [exited] [renaming]" role="tab" data-id="3" style="--ws-color:#3b82f6" title="…">
  <span class="tab-icon">★</span>         <!-- omitted when there's no icon -->
  <span class="tab-badge [busy|waiting|exited]"></span>   <!-- text: "" | "○" | "●" | "✕" -->
  <span class="tab-title">                <!-- while renaming: <input class="rename-input"> -->
    <span class="tab-place">api: </span><span class="tab-what">✳ Fix the login test</span>   <!-- tight: only the second -->
  </span>
  <button class="tab-close icon-button" title="Close (Ctrl+Shift+W)">×</button>
</div>
```

The active tab has the background of a selected row. Badges differ in shape as well as in color: `waiting` a full amber
dot, `busy` a ring, `exited` a red cross.

Status bar:

- left: how many sessions, how many of them wait (a button: goes to the next), then
  `<span class="status-message tone-good|tone-warn|tone-bad|tone-info">` for a while. `tone-bad` and `tone-warn` are
  shown as a card above the bar, with a `.status-close`, and stay longer.
- right: `<span class="git-repo">shop (api)</span> <span class="git-status tone-good|tone-warn|tone-bad">main ^1 ~2</span>`,
  or `<span class="git-none">not a git repository</span>`.

Terminal pane (terminals.js fills it): `<div class="terminal-pane" hidden>` placed `position:absolute; inset:0`
inside `#terminal-host` (a rounded card with background `--bg`) with padding `8px 4px 4px 10px` and no background
of its own. In a split tab each `.split-pane` is a card of its own
(`.terminal-host.split` then draws none), and the focused one has an accent border. Inside: an `.xterm-mount` div
(flex 1) and, after exit, an `.exit-bar` at the bottom: text + `button.primary` "Restart" + `button` "Close tab".

## Tooltips (tooltip.js)

The window draws its own tooltips; the browser never shows one. Native tooltips hide and start over
whenever the title changes, and tab, pane and title-bar titles change several times a second while a
program animates its terminal title (Claude Code's spinner), so they blinked.

- Keep writing `title` (in HTML or `node.title = …`): a MutationObserver moves every `title` to `data-tip`
  (and `aria-description`) as soon as it's set, before the browser can show it. Text that changes often goes
  through `setTip(node, text)` instead, which sets `data-tip` directly. `<option>`s keep their `title`.
- One `#tooltip` element shows the innermost hovered item with a non-empty `data-tip`: after 500 ms, or at
  once within 400 ms of another one hiding (moving along the tabs). It updates in place when the text
  changes or the item is rebuilt under the pointer, keeping its left edge so it doesn't jitter.
- Placed below the item (above when there's no room), centered on the pointer, kept 6 px inside the window.
  Hidden by leaving the item or the window, a click or drag (not again until the pointer leaves that item),
  a key, the wheel, a resize or the window losing focus; moving the pointer brings it back after a key.
- Text: `\n` starts a line; lines after the first are `.tooltip-more` (dimmer). A line ending in a key combo,
  like "New session (Ctrl+Shift+T)", shows it as `span.tooltip-keys`.

## Theme (theme.css, theme.js)

Every color, size and radius is a custom property in `theme.css`, once for `:root[data-theme="dark"]` and once for
`"light"`. The other style sheets use only those, so a new component is right in both. Why it looks as it does:
`specs/decisions/window-look.md`.

- **Surfaces**: `--panel` is the frame (title bar, sidebar, tab bar, status bar), `--bg` the work on it (terminal, start
  screen, the panel's card), `--elevated` what floats (menus, dialogs), `--field` where you type, `--control` a button.
- **See-through**: `--panel` has the opacity from Settings (`--alpha`), painted once. `--bg` is only a tint then, or both
  together would be more opaque than what the user asked for.
- **Text**: `--text`, `--text-2`, `--text-dim`, `--text-faint`, each at least 4.5:1 on every surface, in both themes.
- **Color means something**: `--accent` what is chosen or focused, `--accent-2` a session that waits, `--good` / `--warn` /
  `--bad` / `--info` how something went. Each has an `-ink` for text and a `-soft` for a background.
- **Sizes**: type `--fs-xs` 11, `--fs-sm` 12, `--fs-md` 13 (the usual one), `--fs-lg` 15, `--fs-xl` 22; radii
  `--radius-sm` 4, `--radius` 6, `--radius-lg` 9 (cards, menus), `--radius-xl` 12 (dialogs); rows are `--row` high, and
  buttons and fields `--control-height`.
- **What draws by itself** follows with `onTheme`: the terminals (`setTerminalTheme`), Monaco (codeview.js) and Mermaid
  (diagram.js). A color that goes into an SVG attribute has to be a style instead, or it can't be a `var()`.
- `theme.js` sets `data-theme` before the first paint, from localStorage `cliws.theme` (`dark`, `light` or `system`;
  nothing: dark).

## dialogs.js

```js
export function showMenu({ anchor, title, subtitle, details, items }) // → Promise<value | null>
//   anchor: an Element (menu opens below it, or beside it for sidebar items; kept on screen)
//           or { x, y } client coordinates.
//   details: an element with more to read, under the title.
//   items: [{ label, detail?, keys?, icon?: { symbol, hex? }, disabled?, danger?, value, separatorBefore? }], or { heading }.
//   keys: the shortcut that does the same, 'Ctrl+Shift+O'. danger: it removes something.
//   ↑/↓ move (skipping disabled), Enter picks, 1-9 pick the Nth item, Esc or a click outside → null.
//   Shows the item number (1-9) faintly at the left; `detail` dim at the right.

export function confirmDialog({ title, message, confirmLabel = 'OK', cancelLabel = 'Cancel', danger = false })
// → Promise<boolean>. Enter confirms, Esc cancels. danger: red confirm button, Cancel focused.

// prompts.js has the other questions: pickDialog, promptDialog, choiceDialog.
```

## forms.js

```js
export function workspaceDialog({ overview, existing = null, defaultDir = '', pickFolder, checkCommands, save })
// → Promise<boolean> (true when saved).
//   pickFolder(start) → Promise<string | null>
//   save({ original, name, dir, icon, color, layout, panes, commands, removeCommands, renamedCommands }) →
//   Promise<void>; rejects with an error string, which the dialog shows (and stays open).
//   original = existing?.name ?? null. renamedCommands: [{ from, to }], for the tabs that run them.
//   layout: a layout id ('single', …), always set; panes: one launch value per pane of that layout
//   ({ kind: 'shell' }, { kind: 'tool', tool, profile: null | name } or { kind: 'command', name }), always that many.
//   Title "New workspace" / "Edit workspace". Fields:
//     Name (hint: letters, digits, - and _), In folder (select: None (top level) + every folder by its
//     path, preset to existing.folder or `defaultFolder`), Path (text + "Browse…"), live Preview, Icon,
//     Color, Commands, Layout. `defaultName` pre-fills the name of a new workspace.
//     Icon: "None" + a grid of overview.icons (each drawn in the chosen color, tooltip = name) + a
//           "Custom" text box (1-8 characters, e.g. AP or an emoji). Built-ins are saved by name ("star").
//     Color: "None" + swatches of overview.colors (tooltip = name) + a custom "#RRGGBB" box with a native
//           <input type="color">. Named colors are saved by name ("blue"), custom ones as "#rrggbb".
//     Preview: the icon symbol and the name, in the color, like the sidebar shows it.
//     Commands (commands.js): a row per saved command: name, line, remove; "Add a command" adds an empty one, which
//           doesn't count until something is typed. checkCommands (api.checkCommands) says what is wrong, below the
//           field once it was left, and for all of them before saving. A command that a shown pane runs isn't removed.
//     Layout: overview.layouts ([{ id, name, panes }]) as a radio group of small CSS diagrams
//           (tooltip and label = name; arrows/Home/End move and select,
//           one Tab stop). The chosen diagram numbers its boxes 1-4 left to right, top to bottom
//           (main-side: 1 = big left, 2 = top right, 3 = bottom right) to match the rows below.
//           Then one "Pane N" <select> per pane: Shell, each tool (disabled + " (not installed)" when
//           missing), each profile "Claude Code · work" (disabled when its tool isn't installed), each of
//           the commands above as they're named now (a pane keeps its command under another name).
//           A saved choice stays selectable even when disabled, and a saved profile, tool or
//           command that's gone shows as "(missing profile work)" / "(missing tool x)" / "(missing command dev)",
//           so opening and saving never changes a pane.
//           Switching layouts keeps the first N choices (rows past N are hidden, not cleared, while the
//           dialog is open); new panes start as Shell. Hint below: opening the workspace starts these
//           panes; 1 pane + Shell just opens a shell. Classes: style.css "workspace form: layout".
//   Editing pre-fills from `existing` (icon may be a built-in name or custom text; color a name or #hex;
//   layout from existing.layout / existing.panes; a new workspace starts as 'single' + Shell).
//   Enter in a text field saves; Esc cancels. Save is disabled while Name or Folder is empty.
//   The body scrolls when the form is taller than the window; the buttons stay visible.

export function folderDialog({ overview, existing = null, parent = null, save })   // → Promise<boolean>
//   save({ original, path, color }); fields: Name (no / or \), Inside (a <select class="folder-select"> of
//   folders, minus the folder itself and its subfolders), Color ("Auto" = inherit + swatches + custom),
//   Preview (folder icon + name in the color it will have).

export function worktreeDialog({ current, branches, folder, workspaceName, like, files, save })   // → Promise<boolean>
//   save({ branch, base, path, workspace, copy }). files() → api.worktreeFiles: the files git ignores that the
//   worktree would get, shown as .worktree-files with a box (`copy`). Create waits until they're known.

export function settingsDialog({ overview, theme, flash, preview, openSync, save })   // → Promise<boolean>
//   In groups: Appearance, Sidebar, When a session waits for you, Your CLIs.
//   Theme: Dark, Light or As Windows (radio buttons, .choice);
//   Window backdrop: radio cards .backdrop-choice (none | mica | acrylic, disabled when unsupported);
//   Background opacity: input.opacity-range (minOpacity-100, disabled with no backdrop);
//   Default folder color: swatches. preview({ theme, backdrop, opacity }) on every change;
//   Taskbar button: a checkbox, on when `flash` is. save({ theme, folderColor, backdrop, opacity, flash }).
//   Config sync…: openSync(unsaved) opens it on top; `unsaved` says whether something here isn't saved yet. It
//   resolves to 'save' or 'close', what Settings has to do next, or to null: stay open.

export function isDialogOpen() // → boolean; app.js ignores its shortcuts while true.
```

All of them render into `#overlay-root`, trap focus while open, and give focus back to the element that had it
before (often a terminal) when they close. The key that opened or closed one does nothing more while it's held
down: its repeats would pick something in a menu that just opened, or answer the program in the terminal.

## terminals.js

```js
export class TerminalSession {
  constructor({ api, pane, dir, workspace, launch, fontSize, windowsBuild, asides, onExit, onCloseRequest,
                onTitle, onOpenFile, onWebAddress, closeLabel = 'Close tab' })
  setCloseLabel(text)    // the exit bar's close button: 'Close tab', or 'Close pane' in a split tab
  async start()          // creates xterm in `pane` (once), fits, calls api.openSession. Throws Error(message).
                         // The pane must be visible (tabs.js calls show() first).
  show(); hide()         // pane.hidden = false/true; show() fits and focuses
  focus()                // leaves the keyboard in the find bar if it's there
  find()                 // opens the find bar, or gives the open one the keyboard
  fit()                  // fit to the pane; sends api.resize when rows/cols changed
  setFontSize(px)
  setWorkspace(name)     // the workspace got another name; used at the next restart
  // module function: setSeeThrough(on): see-through terminals draw no background (allowTransparency +
  // a clear theme background); live ones switch too. setTerminalTheme('dark' | 'light') likewise.
  // module function: columnsWidth(columns, fontSize): how wide that many characters are, in px
  async restart()        // after exit: clear the screen, start the same launch again
  close()                // api.close(id) and dispose xterm; safe to call twice
  handleExit(code)       // tabs.js calls this on the session-exit event
  get sessionId()        // backend id, null before start
  get exitCode()         // null while running
  get running()
  get title()            // last title the program set (OSC 0/2), or ''
  activity(now)          // 'seen' | 'busy' | 'waiting'
  markSeen(now)
}
```

- xterm options: the mono font stack, `fontSize`, `lineHeight: 1.1`, `cursorBlink: true`,
  `scrollback: 10000`, `allowProposedApi: true`, a dark and a light theme with `background` = `--bg` and a full
  16-color palette, and `windowsPty: { backend: 'conpty', buildNumber: windowsBuild }` when `windowsBuild` is set.
- Addons: Fit; Unicode11 (`term.unicode.activeVersion = '11'`); WebGL inside try/catch, disposed on
  context loss (xterm then uses its DOM renderer). Not for the light theme on a see-through window: WebGL draws dark text
  too thin there. In the light theme `minimumContrastRatio` darkens colors that programs chose for a dark terminal.
- `onData` → `api.write(id, data)`; `onBinary` → `api.writeBytes(id, bytes)`. Nothing else is ever written.
- Output: `api.openSession({ …, onOutput })` → `term.write(bytes)`, and record the time.
- Keys (`attachCustomKeyEventHandler`, keydown only): Ctrl+C **with a selection** → copy, clear the selection,
  don't send. Ctrl+Shift+C → copy. Ctrl+V and Ctrl+Shift+V → return false without preventDefault, so the
  browser's own paste reaches xterm's textarea and xterm pastes (bracketed when the program asked for it).
  Everything else → true. app.js handles its shortcuts in a capture-phase listener before xterm sees them.
- Right-click in the pane: preventDefault; with a selection, copy and clear it.
- Links (outputlinks.js): with Ctrl held, and only then, the line under the pointer goes to `api.outputLinks(dir, text)`,
  which says what in it names a file (`src/files/output.rs`; the page never decides). One lookup at a time, for a line
  that stayed 60 ms. Ctrl+click calls `onOpenFile({ path, line, column })`; tabs.js opens it with `review.openFile`.
  The press on a link is kept from the program and from the selection.
- Web addresses: `api.webLinks(text)` finds them in the same line (`src/web.rs`). Links a program makes itself (OSC 8)
  come from xterm.js through `linkHandler`, which it asks for `http` and `https` only. Ctrl+click on either calls
  `onWebAddress(address, at)` with the program's own text; tabs.js gives it to `showWebAddress`, and only what
  `api.webAddress` makes of it is ever shown, copied or opened.
- Finding (findbar.js): one `FindBar` per terminal, made by `find()` and gone when it closes; nothing of it is kept.
  It lies over `.xterm-mount`, so the terminal keeps its size and no program draws anew, and goes to the bottom when
  the match it stands on would be under it. `@xterm/addon-search` finds and marks, but sees the terminal through
  `SearchedTerminal`: by itself it keeps its place in the user's selection, so Ctrl+C would copy the match instead of
  stopping the program. The bar looks again at most every 250 ms while output comes in, and not in a hidden tab.
- Copy: `navigator.clipboard.writeText`, falling back to `document.execCommand('copy')` with a temporary textarea.
- After exit: show `.exit-bar` ("Process exited with code N" + Restart + Close tab). Restart → `restart()`;
  Close tab → `onCloseRequest()`. Enter in the terminal restarts; other input is ignored. Call `onExit(code)`.
- Activity (keep these numbers here, one place): `QUIET_MS = 1500`. A bell not yet seen → `waiting`.
  Output newer than the last `markSeen` that left something new on the screen → `busy` if it came in the last
  `QUIET_MS`, else `waiting`. Otherwise `seen`. New is what `hasNews` says: the lines are kept as they were just before
  the first output the user hasn't seen, and compared when someone asks. Programs draw the same screen again when they
  lose the keyboard, so output alone says nothing. `asides` (from the overview) are left out of it.
- `fit()` only when the pane is visible; skip if the proposed size is unchanged.

## review.js

`createReview({ root, api, host })` → `{ isOpen, toggle, show(view), openFile(dir, path, options), setDir, refresh, restore }`. app.js calls
`setDir` with the folder the status bar follows, and `refresh` every 3 s and on window focus. `host` is what the
panel needs from app.js (status messages, the Open menu, focus); the panel never sees a `TerminalSession`.

- One load at a time (`refresh` → `load`): always `gitChanges`, then what the open view needs. An answer for a
  folder that isn't shown anymore is dropped. The list and the diff are rebuilt only when their data changed.
- **Looked at**: `looked` maps a file to the `stamp` it had when its diff was on screen in a focused window. A
  different stamp shows the dot. Staging keeps files looked at (`carry`).
- **Comments** belong to a repository and a scope: `'work'`, or a commit id. They keep the text of their lines,
  and `locate` finds them again after every change (nearest match; a very short text only nearby). Not found:
  shown on top as "these lines changed". Kept in sessionStorage only, never in config or logs.
- While a comment is being written the diff doesn't change under it; the new version shows when it's done.
- git actions go through `run` (or `act`, when only success matters): one at a time. git's message stays in
  `.review-error` until closed; if the panel was closed, it opens. With `files: true`, open documents are saved
  first. A click counts as soon as git is done, also before the panel shows the result. What decides by
  `state.changes` (undo, commit, continue, stage a file with conflicts) waits for `caughtUp`.
- `checkout()` opens the list of branches, also while the panel is closed (the status bar's branch).
- Parts of a diff: `DiffView.show` gets `parts` and `onPart`. A part names a block, or lines in it, by position
  plus the diff's `key`; the backend does nothing when the file's diff has another key by then.
- The panel is a grid column (`--review-width`, localStorage `cliws.reviewWidth`; open or not in
  `cliws.reviewOpen`). It gets no wider than leaves the terminals 80 columns (`--columns`, their width at the text
  size), or than its usual 46% in a window without room for that. `.wide` covers the terminals instead, so they keep
  their size. Container queries put the list beside the diff from 900px.
- Everything from git is untrusted text: `textContent` only.

## lasttabs.js

`createLastTabs({ root, api, host })` → `{ load, changed, quitting, closing, reopenClosed }`. Spec: `specs/reopen-tabs/spec.md`.

- app.js calls `load()` once at the start, `changed()` whenever a tab changed (at the end of `renderTabs`), and
  `quitting()` before `api.quit()`. `changed` saves only what differs from `state.json`, one save at a time.
- What is saved is what the next start should offer: the open tabs, or with none open, what is still on offer.
- The offer is drawn when it changes, never on a timer. **Reopen** asks `api.returningTabs`, then calls
  `host.open` (`reopenTabs` in tabs.js); tabs whose directory is gone stay on offer. **Forget** drops it.
- Only `rememberedTab` in tabs.js says what is remembered of a tab. Never a program's title: it can quote a
  conversation.
- Closed tabs (Ctrl+Shift+Z): `closeTab` calls `closing(tab, place)` before the tab goes, and `reopenClosed()` brings
  back the last one, one at a time. The last ten are kept, only in memory. `place` (`placeOf` in tabs.js) has the
  tab's id, which it gets back, and the ids left of it: it goes right of the nearest one that is still open. One
  whose directory is gone goes behind the others, and is tried again after them.

## jump.js

`createJump({ host })` → `{ open(), refresh() }`. app.js calls `open` for Ctrl+Shift+P, and `refresh` when a tab
closed. `host` is what the box needs from app.js: the tabs, workspaces and recent folders as plain data, the search for
files, and going to one. What is listed, in which order and what matches is decided here; the list itself is `pickDialog`'s.

- Order: waiting tabs, the other tabs, workspaces, recent folders, each by last use (`tab.lastUsed`, set by
  `activateTab`). It's taken when the box opens and then stays: only tabs that close leave it. The tab the user is in
  is listed ("current"), but another place is selected first, so Enter alone goes to a waiting tab or the last one.
- Every typed word has to be in what the row shows: a tab's name, its workspace, or what one of its programs says it's
  doing; a workspace's name, folder, or the last name of its directory; a recent folder's name.
- A tab is known by its id, never by its position. When the selected row's tab closes, nothing is selected.
- **Files** are those of the active tab's directory (`api.fileFind`, the search of the Files view), listed below the rest
  when they come in. The files on show are always of the text in the box: an older answer is dropped. One search runs at
  a time, 150 ms after the last key; at most 50 are listed. `review.openFile` opens one. Its path is matched by the
  backend, so accents count, unlike in the other places.
- Enter before anything is listed opens the first file that comes in, unless something else is typed.
- Picking a workspace or recent folder opens its Open menu in the middle of the window (the sidebar may be hidden).
- **Actions** (`host.actions()`, `host.runAction(id)`; from `actions.js`): all of them after a `>`. Without it, only those of
  which a word was begun, below the files, and only once the files are in: an Enter that comes early opens a file, and
  never runs something.
- One more kind of place: add it to `places()`, with a `heading` and a `go()`. The top of the file says what a place
  is. One that comes in later calls `redraw()`, which adds rows without moving the selected one.

## app.js

- State: `overview`, font size (localStorage `cliws.fontSize`, default 14, 9-28),
  sidebar hidden (localStorage `cliws.sidebarHidden`).
- Start: `api.resetSessions()`, load the overview, render, wire events. Show `configError` in the status bar.
  Welcome (`#welcome`) visible only with no tabs; `#welcome-text` says to create a workspace when there are none.
- Actions: `RUN` says what each id of `actions.js` does. The shortcuts, the jump box, the start screen and the list of keys
  all go through `runAction(id)`. A new one: a line in `ACTIONS`, and what it does in `RUN`. No action writes to a session.
- Open folder (`#open-folder`, Ctrl+Shift+O) → `api.pickFolder`, then the Open menu for that folder (no
  workspace). Recent folders (`overview.recentDirs`, first 5) in `#recent-list`: click → Open menu; `⋯` /
  right-click → Open…, Save as workspace…, Remove from this list. Right-click a tab → "Save folder as workspace…"
  (tabs without a workspace) and "Close tab". Saving such a folder moves its tabs into the new workspace.
- Settings (`#open-settings`, Ctrl+,) → `settingsDialog`; its previews set `--alpha` / `body.see-through` and
  call `api.previewBackdrop`; Cancel puts the saved look back. `applyAppearance(overview.appearance)` runs on
  every overview refresh (not while previewing) and calls terminals.js `setSeeThrough`.
- Config sync (sync.js): `configSyncDialog` → `api.syncCompare(profile)` when it opens and when a profile is picked,
  never before. `api.syncApply(id)` writes only the comparison with that id, as far as nothing changed since; then the
  dialog compares again. Paths, lines, names and commands go in through `textContent`. **Copy** puts Claude Code's
  commands on the clipboard; nothing runs them or types them. Those shown before are in a `details`, which starts open
  when they were new in this dialog. It resolves to true for **Edit shared files**: then
  `editSharedFiles` in app.js makes them and shows Files in a tab in their directory.
- "+" in the tab bar (and Ctrl+Shift+T) → menu: what can run where the user is (`hereTarget`), so Enter alone gives another
  shell there. Below, under "Somewhere else": "Choose a folder…" (→ `api.pickFolder(startDir)`), recent folders and each
  workspace → then the Open menu for that folder. Its "Resume…" is for where the user is (`hereTarget`).
- **Resume…** (`resumeSaved(target, pane = null, only = null)`): `pickSavedSession`, then a new tab, or `pane` if one is given.
  It runs in the saved session's own directory. The tab belongs to the workspace it was picked from if that has this
  directory, else to the first one that does, else to the directory. A split tab stays what it is; a tab with only
  that empty pane moves along. `only`, `{ id, name }` of a CLI: the list starts with that one's, and the switch shows
  every CLI's in every directory.
- The version: in the tooltip of "CLI Workspaces" and on the start screen, from `api.about()`.
- Every 500 ms (`updateBadges`): re-render tab and pane badges, and the dots in the sidebar; if `document.hasFocus()`, `markSeen` the
  active tab's focused pane. All of it in place: a row that is replaced loses the click that is going on.
  Then `attention.update`: how many tabs have the dot, and a flash for a session that starts waiting while the
  window doesn't have the focus (`cliws.flashTaskbar` in localStorage turns the flash off). On `blur` the focused
  pane counts as seen for another 500 ms, because a program may draw its screen anew when it loses the focus.
- Shortcuts (window `keydown`, **capture** phase; skipped while `isDialogOpen()`): Ctrl+Shift+T, Ctrl+Shift+W,
  Ctrl+Tab / Ctrl+Shift+Tab, Ctrl+PageDown / Ctrl+PageUp (next/previous), Ctrl+1…9, Ctrl+Shift+N,
  Ctrl+Shift+B (toggle sidebar), Ctrl+Shift+G (review panel), Ctrl+Shift+L (layout menu), Ctrl+Shift+O (open folder), Ctrl+, (settings),
  Ctrl+Shift+R (rename the active tab), Ctrl+Shift+Z (bring back the last closed tab; redo in text fields and
  documents), Ctrl+Shift+P (the jump box), Ctrl+Shift+/ (the list of keys), Ctrl+Shift+A (the next waiting pane), Ctrl+Shift+F (in a terminal or its
  find bar: `session.find()`; elsewhere search the sidebar; Ctrl+F too, outside terminals and other text fields),
  Alt+Arrow (pane focus, split tabs only),
  Ctrl+= / Ctrl+- / Ctrl+0 (text size, all tabs). F5 and Ctrl+R
  outside a terminal → preventDefault (no page reload). Handled keys: preventDefault + stopPropagation.
- Refresh the overview on window focus and every 30 s.
- Window close with running sessions: `api.onConfirmQuit(n)` → `confirmDialog` (danger) → `api.quit()`.
- Disable the browser's context menu everywhere except text inputs.
- A link in a PDF would replace the whole window, so the backend refuses it (`stay_on_page` in `src/web.rs`) and
  `api.onLinkRefused(address)` gives it to `showWebAddress`, at the pointer (`api.pointer()`: the page never sees a click
  in that frame).

## tabs.js

`createTabs({ api, host, fontSize })`; what `host` has to provide is listed above it. It keeps the open tabs:
`{ tabId, target: { dir, workspace, name, symbol, hex }, layout, split: { x, y }, panes, dividers, focus, view }`, each pane
`{ tab, box, header, content, session, launch, before, programTitle, error }`. Others read a tab, and only tabs.js changes one.

- It tells app.js: `tabShown(tab)`, `frontChanged()`, `tabsChanged()` when the tab bar was drawn anew, `tabRetitled(tab)`,
  `tabClosing(remembered, place)` and `tabClosed(tab)`. app.js passes it on to the sidebar, the status bar and the others.
- app.js asks it: `list()`, `active()`, `show(tab)`, `open(target, launch)`, `openWorkspace(name)`, `close(tab)`, `focus()`, …:
  all of it is in the object at the end of the file.
- What can run in a pane (a *launch*) and where (a *target*) is in launches.js, for the menus in app.js too.
- Tabs: render the tab bar; click → activate; middle-click or × → close (`confirmDialog` "End api: claude? It's
  still running." when running). Title (`tabTitle`): the name the user gave the tab, else
  `<target.name>: <focused pane>`, where a pane is its user name, else its program's title (OSC 0/2 from xterm.js
  `onTitleChange`, tidied by `tidyTitle`: `C:\...\cmd.exe - ping  x` → `cmd - ping x`), else
  `shell | claude | claude:work`. A title change updates the tab, pane header and window title in place
  (`onPaneTitle`; no tab bar rebuild); the native window title is throttled to 2/s (titlebar.js). Tooltip
  (`setTip`, so a showing one updates in place): the whole title, the program's title when the name hides it,
  what was started, the folder, "Double-click to rename".
- Rename: double-click a tab (counted with `event.detail`, because each click rebuilds the tab bar and no
  `dblclick` comes), its right-click menu, or Ctrl+Shift+R; double-click or right-click a pane header for a pane.
  An `input.rename-input` replaces the title in place (`state.renaming`; `renderTabs` moves it, with its text and
  caret, across rebuilds). Enter or blur keeps (unchanged text keeps the tab automatic), Esc cancels, empty = the
  automatic name. `cleanName`: no control characters, single spaces, at most 80 characters. Names live on the tab or
  pane, survive restarts of its program, and are remembered with the tab. Nothing is sent to the session.
- Tabs hold 1-4 **panes** in a preset layout (`single`, `columns`, `rows`, `main-side`, `grid`; panes numbered
  left to right, top to bottom, `main-side` pane 1 = the big one). Each tab has a `.tab-view` in
  `#terminal-host` (hidden unless active) with absolutely positioned `.split-pane` boxes (`placeRect`: fractions of
  the view minus a 2px gap) and `.pane-divider.x|.y` grab bars that drag the split (15-85%, double-click = even).
  A pane is either a `.terminal-pane` with its `TerminalSession`, or empty: a `.pane-picker` listing Shell, the
  tools, the profiles, the workspace's commands and Resume… (keys 1-9, arrows). Nothing starts in a pane unless the
  user picks it or saved it.
- Opening a tab (`openLayoutTab`): build the view and panes, activate it, then start every pane at once. A
  one-pane tab that fails is removed and the error goes to the status bar; in a split tab a failed pane becomes a
  picker that says why. Split tabs show a `.pane-header` per pane (number, label = the pane's name or
  "Shell"/"Claude Code · work"/"dev" for a saved command, dim `.pane-title` = its program's tidied title, badge,
  ×); × ends that pane's session (asking if it runs) and leaves the pane empty. The exit bar's button says "Close
  pane" there. A saved command's title doesn't count while it is only the path of its shell.
- Reopening tabs (`reopenTabs`): all of them are built in one go, before anything is waited for, so none flashes
  by. A pane gets a shell, or a picker with `pane.before`, the CLI that ran there, on top. Before that comes
  Resume… for only that CLI's saved sessions (`pane.resumeFrom`, from `returning` in `src/tabs.rs`), if it is installed.
  The first output of reopened tabs counts as seen.
- Layout button `#tab-layout` (and Ctrl+Shift+L) → menu: the 5 layouts, "Even sizes", and "Save as the layout of
  <workspace>" (calls `saveWorkspace` with the tab's layout and each pane's launch; a reopened pane that waits
  saves as the CLI or command that ran there, any other empty pane as a shell). A smaller layout drops empty
  panes first, then ended ones, then the last ones, asking before ending any.
- Focus: one focused pane per tab (focusin / click on its header); Alt+Arrow moves between panes of a split tab.
  Only the focused pane is marked seen, so another pane that went quiet after new output shows the waiting dot
  (in its header, and on the tab).
- Re-fit the active terminal on window resize (ResizeObserver on `#terminal-host`, debounced) and when the
  sidebar is toggled.
- Session exits: `api.onSessionExit` → the pane's `session.handleExit(code)`.

## sidebar.js

`createSidebar({ api, host })`; what `host` has to provide is listed above it. It keeps what is chosen, which folders are
closed, and the search. `setSelection` is the only code that changes what is chosen, so there is never more than one.

- app.js tells it: `update()` after a new overview, `placeTabs()` when tabs came, went or moved, `paintTab(tab)` for one
  with another title, `paintBadges(time)`, `tabShown(tab)`, `tabClosed(tab)`. `listen()` comes last at the start.
- app.js asks it: `selectedWorkspace()`, `isSearchBox(node)`, `focus()`, `focusSearch()`, `newWorkspace()`,
  `newFolder()`, `saveFolderAsWorkspace(dir)`, `openRecent(dir, anchor)`.
- The tree: renders `overview.tree` as specified above, skipping what's inside closed folders (closed paths in
  localStorage `cliws.collapsedFolders`), count of workspaces in `#ws-count`. Click a folder → select and open /
  close it; its `⋯` or right-click → New workspace here…, New folder inside…, Expand/Collapse, Edit…, Remove…
  (confirm: what's inside moves up). Right-click on empty space → New workspace…, New folder…, Open a folder….
  Drag a workspace or folder onto a folder (or onto a workspace: its folder; or empty space: the top level) →
  `moveWorkspace` / `saveFolder`; `.drop-target` / `.drop-top` mark where it goes. Keys: → opens a folder (or
  steps into it), ← closes it (or goes to the parent folder), Enter/Space on a folder toggles it, F2 / Delete
  edit / remove folders too. "New folder" (button) and "+ New workspace" use the selected folder.
  **Search** (`#ws-search`, Ctrl+Shift+F or Ctrl+F outside a terminal, or just type a letter in the list):
  filters as you type, `#sidebar.searching` while it does. Words are matched case- and accent-insensitively
  ("da nang" finds "Đà Nẵng"); every word must be in the workspace's name, its sidebar folder's path, or the
  name of its folder on disk (not the whole path: "d" would match everything on D:). A folder matches by its
  path, so everything inside a matching folder shows. The tree shows the matches plus the folders above them,
  all open (closing one lasts until the search changes; the saved closed folders are untouched); matches are
  marked with `mark.search-hit` in `.ws-name` / `.folder-name` / `.recent-name`; `#ws-count` says `3/12`.
  Recent folders are filtered by name too (all of them, not only the first 5). In the box: ↓ → the first
  result, Enter → its Open menu (first workspace; opening something there clears the search), Esc clears, Esc again → back to the terminal. In the list:
  Backspace edits the search, Esc ends it; ending it opens the folders above the selected item. Saving,
  creating or moving an item the search would hide ends the search.
  Workspaces: Click a workspace → select it and
  open the **Open menu** anchored to it: "Shell" (detail = `overview.shell`), each tool (disabled with detail
  "not installed" when missing), then each profile ("Claude Code · profile work"),
  then the workspace's saved commands, then Resume…. Picking opens a tab there.
  A workspace with a saved layout gets "Saved layout" first in that menu, and a layout mark in its row.
  Double-click → open it right away: its saved layout, else a shell. `⋯` button or right-click → menu: Open…, Edit…, Remove… (confirm, danger:
  "Remove workspace api? The folder itself is not touched."). Keyboard on the list: ↑/↓ select, Enter open menu,
  F2 edit, Delete remove.
  Rows of open tabs (`placeSessionRows`): click → that tab; × or middle-click → close; right-click → the tab's menu; on the
  keyboard Enter, F2 (rename) and Delete (close). A row that stays is never replaced, and only its text changes.
- "New workspace" (and Ctrl+Shift+N) → `workspaceDialog` with `defaultDir` = the active tab's folder or
  `overview.startDir` and `defaultFolder` = the selected folder. After saving: reload the overview, open its
  folder, select the new workspace, status message.

## statusbar.js

`createStatusBar({ api, host })` → `showMessage(text, tone, ms)`, `countSessions(kinds, waiting)`, `refreshGit()`, `branch()`.

- Left: how many sessions there are, and how many wait and which (`waiting`: their names, the one a click goes to first;
  the tooltip has them all; a click: `host.goToWaiting`), then a message for 6 s. What went
  wrong is a card above the bar for 12 s, longer while the pointer is on it, and has a ×.
- Right: git for the active tab's folder (or the selected workspace with no tab), polled every 3 s,
  one request at a time, stale answers ignored. Drawn VS Code-style: repo icon + name, branch icon + branch
  (commit icon when detached), `1↓ 2↑` when behind/ahead, then `+1 ~2 ?1 !1` or ✓, each with a tooltip.

## The Files view

The panel's first view (spec: `specs/files/spec.md`): the active tab's
directory as a tree, and the documents open from it. It never writes to a
session.

| File | What |
|---|---|
| `files.js` | the view: the tree, its menu, finding, copy and paste, drag and drop |
| `documents.js` | open documents: which viewer, saving, what changed on disk |
| `codeview.js` | Monaco: text, and the comparison with another version |
| `markdown.js`, `markdown.css` | a Markdown file as a page, edited block by block |
| `diagram.js` | Mermaid, for pages and `.mmd` files |
| `notebook.js` | `.ipynb`: cells and saved outputs, never run |
| `media.js`, `media.css` | images, PDF, sound, video, an HTML file as a page |
| `tableview.js`, `tableview.css` | CSV and TSV as a table |
| `files.css` | the view, the tree, the document bar and banners |

### A viewer

Every viewer is a function `create…({ doc, api, host })` that returns

```js
{
  element,    // fills the document area: `flex: 1 1 auto; min-height: 0`, scrolls inside itself
  tools,      // buttons and selects for the document's bar, may be []
  update(),   // doc.text or doc.stamp changed: redraw, keep the scroll position
  focus(),
  destroy(),  // let go of listeners, observers, media
  // Only for one that can be typed in:
  editing,    // true while something typed isn't in the file's text yet; closing then waits
  commit(),   // take it in, or write it; false (or a promise of it) when that isn't possible
  // Only where it means something:
  writing,    // true while it writes the file itself (tables): nobody else reads it then
  goTo(anchor), // scroll to the heading a link means (Markdown)
}
```

`doc`:

```js
{
  dir, path, name,   // path is relative to dir, with '/'; name is its last part
  file,              // full path
  stamp,             // another string whenever the file changes on disk
  text,              // the text now, edits that aren't saved included; null for a viewer that reads the file itself
  readOnly,          // null, or why it can't be changed
}
```

`host`:

```js
{
  message(text, tone),        // the status bar; tone: 'good' | 'warn' | 'bad' | 'info'
  open(path, { line, anchor } = {}), // open another file of the same directory as a document
  edit(doc, text),            // the document's new text; it's saved like typed text. Calls update() afterwards
  typing(),                   // `editing` may be another now, without an input event: closing the window asks it
  saved(doc, before, stamp),  // the viewer changed the file itself (tables), from this stamp to that. A promise
  copy(text, what),           // to the clipboard, and says "Copied <what>."
  colorize(node, language),   // colors the code in `node` in place; a promise, never rejects
  recall(key, fallback),      // a remembered setting (localStorage, JSON)
  remember(key, value),
}
```

File contents are untrusted: DOM calls and `textContent` only, no `innerHTML`,
no `insertAdjacentHTML`, no `document.write`. Colors and sizes come from the
variables in `theme.css`; shared parts (`el`, `button`) from
`parts.js`, icons from `icons.js`, menus from `dialogs.js`.
