// The CLI Workspaces window: its state, the session tabs and their panes, menus of what
// to run, keyboard shortcuts, and the wiring between the modules: the sidebar, the
// status bar, the panel on the right. See README.md for the contract between them.
//
// Hard rules (CLAUDE.md):
// - This module never writes to a session. Only TerminalSession forwards what
//   the user types; nothing here sends keys, prompts or commands.
// - Workspace names, folders, profile names, program titles and error messages
//   are untrusted text: they go into the DOM through textContent only.
// - No network, no secrets, no inline handlers (CSP).

import { ACTIONS, action, actionFor, keyCaps } from './actions.js';
import { api } from './api.js';
import { createAttention, nextWaiting } from './attention.js';
import { showMenu, confirmDialog, isDialogOpen } from './dialogs.js';
import { askFocus } from './focus.js';
import { settingsDialog } from './forms.js';
import { TerminalSession, setSeeThrough, setTerminalTheme } from './terminals.js';
import { onTheme, setTheme, theme, themeChoice } from './theme.js';
import { initTitlebar, setContextTitle } from './titlebar.js';
import { icon } from './icons.js';
import { createJump } from './jump.js';
import { createReview } from './review.js';
import { createLastTabs } from './lasttabs.js';
import { cssColor, el, errorText, folderName, plural, readStorage, setText, writeStorage } from './parts.js';
import { choiceDialog } from './prompts.js';
import { pickSavedSession } from './resume.js';
import { configSyncDialog } from './sync.js';
import { shortcutsDialog } from './shortcuts.js';
import { RECENT_SHOWN, createSidebar } from './sidebar.js';
import { initSidebarWidth } from './sidebarwidth.js';
import { createStartScreen } from './startscreen.js';
import { createStatusBar } from './statusbar.js';
import { initTooltips, setTip } from './tooltip.js';
import { showWebAddress } from './webaddress.js';

// ---------------------------------------------------------------------------
// Settings

const FONT_SIZE = { initial: 14, min: 9, max: 28 };
const STORAGE = {
  fontSize: 'cliws.fontSize',
  sidebarHidden: 'cliws.sidebarHidden',
  flashTaskbar: 'cliws.flashTaskbar',
};

const BADGE_MS = 500; // tab badges and "seen" marking
const GIT_POLL_MS = 3000; // git status in the corner
const OVERVIEW_MS = 30000; // workspaces, tools, profiles
const FIT_DELAY_MS = 60; // debounce for re-fitting after the terminal area resizes
const PENDING_EXIT_MS = 10000; // keep an exit for a not-yet-known session id this long
const SHOWN_SEEN_MS = 4000; // after a tab is shown (or opened), all its panes count as seen this long
const LEFT_SEEN_MS = 500; // after the user leaves the window: a program may draw its screen anew when it loses the focus

/** Tab badge per TerminalSession activity (plus 'exited'). */
const BADGES = {
  seen: { className: '', text: '', title: '' },
  busy: { className: 'busy', text: '○', title: 'Working' },
  waiting: { className: 'waiting', text: '●', title: 'Waiting for you' },
  exited: { className: 'exited', text: '✕', title: 'Exited' },
};

const NO_WORKSPACES_TEXT =
  'No workspaces yet. Make one for a folder you work in, or open any folder without saving it.';

const TEXT_INPUT_TYPES = new Set(['text', 'search', 'url', 'email', 'tel', 'number', 'password']);

// The clock passed to TerminalSession.activity() / markSeen(). Keep it in one place.
const clock = () => Date.now();

// ---------------------------------------------------------------------------
// DOM and state

const byId = (id) => document.getElementById(id);

const dom = {
  sidebar: byId('sidebar'),
  openFolder: byId('open-folder'),
  openSettings: byId('open-settings'),
  review: byId('review'),
  toggleReview: byId('toggle-review'),
  toggleFiles: byId('toggle-files'),
  tabs: byId('tabs'),
  newTab: byId('new-tab'),
  tabLayout: byId('tab-layout'),
  terminalHost: byId('terminal-host'),
  welcome: byId('welcome'),
  welcomeText: byId('welcome-text'),
  showShortcuts: byId('show-shortcuts'),
  commandCenter: byId('command-center'),
};

const WELCOME_TEXT = dom.welcomeText.textContent;

const state = {
  /** Last answer of api.overview(), normalized; null until the first one arrives. */
  overview: null,
  overviewSeq: 0,
  configErrorShown: null,

  /**
   * { tabId, target: { dir, workspace, name, symbol, hex }, layout, split: { x, y }, panes, dividers,
   *   focus, view, closed, fitTimer }; each pane: { tab, box, header, content, session, launch, ... }
   */
  tabs: [],
  active: -1,
  nextTabId: 1,
  /** Goes up with every tab that is shown, so that `tab.lastUsed` tells which one was used last. */
  uses: 0,
  /** The tab or pane being renamed: { kind: 'tab' | 'pane', target, input, initial, moving }, or null. */
  renaming: null,

  /** True while the settings dialog previews a look; overview refreshes then leave it alone. */
  previewing: false,
  fontSize: loadFontSize(),
  /** Whether the taskbar button flashes when a session starts waiting. */
  flashTaskbar: readStorage(STORAGE.flashTaskbar) !== 'false',
  sidebarHidden: readStorage(STORAGE.sidebarHidden) === 'true',

  /** Session exits that arrived before their tab knew its session id: id -> { code, at }. */
  pendingExits: new Map(),
  fitTimer: 0,
  quitAsking: false,
};

/** The status bar: sessions, messages, git (statusbar.js). */
const statusBar = createStatusBar({
  api,
  host: {
    dir: gitDir,
    goToWaiting: () => run(goToWaiting),
    showBranches: () => review.checkout(),
    showChanges: () => review.show('changes'),
  },
});
const { showMessage } = statusBar;

/** The workspaces, folders and open tabs on the left (sidebar.js). */
const sidebar = createSidebar({
  api,
  host: {
    overview: () => state.overview,
    ensureOverview,
    refreshOverview,
    findWorkspace,
    samePath,
    tabs: () => state.tabs,
    activeTab,
    tabText(tab) {
      const pane = tab.panes[tab.focus] ?? tab.panes[0];
      return { name: tab.name || (pane ? paneText(pane) : 'empty'), tooltip: tabTooltip(tab).replace(/\nDouble-click to rename$/, '') };
    },
    layoutText(ws) {
      const { info, panes } = savedLayout(ws);
      return `${info.name} (${panes.map(launchLabel).join(', ')})`;
    },
    clock,
    waitingTabs,
    paintBadge,
    paintDot: (badge, waiting) => paintBadgeSpan(badge, waiting ? 'waiting' : 'seen'),
    openMenu: (ws, anchor) => openLaunchMenu(workspaceTarget(ws), anchor),
    openFolderMenu: (dir, anchor) => openLaunchMenu(folderTarget(dir), anchor),
    openWorkspace,
    openFolder,
    showTab: (tab) => activateTab(state.tabs.indexOf(tab)),
    renameTab(tab) {
      activateTab(state.tabs.indexOf(tab));
      startRename('tab', tab);
    },
    closeTab,
    tabMenu,
    renameWorkspace(from, to, commands) {
      renameTabCommands(from, commands);
      if (to !== from) renameTabTargets(from, to);
    },
    adoptTabs,
    renderTabs,
    selectionChanged() {
      if (!activeTab()) refreshGit();
    },
    focusTerminal,
    showSidebar() {
      if (state.sidebarHidden) toggleSidebar();
    },
    run,
    message: showMessage,
  },
});

/** The panel on the right: files, changes, history, worktrees (review.js, files.js). */
const review = createReview({
  root: dom.review,
  api,
  fontSize: state.fontSize,
  host: {
    message: (text, tone) => showMessage(text, tone),
    resized: () => fitActiveSoon(),
    focusTerminal,
    workspaceAt: () => (activeTab() ? activeTab().target.workspace : sidebar.selectedWorkspace()),
    openMenu: (dir, anchor) => openLaunchMenu(targetForDir(dir), anchor),
    sessionsIn: (dir) => state.tabs.filter((tab) => isInside(tab.target.dir, dir)).length,
    workspacesChanged: () => refreshOverview(),
    gitChanged: () => refreshGit(),
    branchAt: () => statusBar.branch(),
    opened(view) {
      dom.toggleFiles.setAttribute('aria-expanded', String(view === 'files'));
      dom.toggleReview.setAttribute('aria-expanded', String(view !== null && view !== 'files'));
    },
  },
});

/** The tabs of last time: remembering the open ones, and the offer on the start screen (lasttabs.js). */
const lastTabs = createLastTabs({
  root: byId('last-tabs'),
  api,
  host: {
    message: (text, tone, ms) => showMessage(text, tone, ms),
    tabs: () => state.tabs.map(rememberedTab),
    describe(tab) {
      const ws = tab.workspace ? findWorkspace(tab.workspace) : null;
      const target = ws ? workspaceTarget(ws) : targetForDir(tab.dir);
      return { place: target.name, ran: tabLaunches({ target, panes: tab.panes }), symbol: target.symbol, hex: target.hex };
    },
    open: reopenTabs,
  },
});

/** The box behind Ctrl+Shift+P: go to a tab, a workspace, a recent folder or a file by name (jump.js). */
const jump = createJump({
  host: {
    tabs: () =>
      state.tabs.map((tab) => ({
        id: tab.tabId,
        name: tabTitle(tab),
        workspace: tab.target.name,
        dir: tab.target.dir,
        programs: tab.panes.flatMap((pane) => [pane.name, paneProgramTitle(pane)]),
        symbol: tab.target.symbol,
        hex: tab.target.hex,
        waiting: tabActivity(tab, clock()) === 'waiting',
        active: tab === activeTab(),
        lastUsed: tab.lastUsed,
      })),
    workspaces: () => (state.overview?.workspaces ?? []).map((ws) => ({ ...workspaceTarget(ws), folder: ws.folder })),
    recentDirs: () => state.overview?.recentDirs ?? [],
    hasTab: (id) => state.tabs.some((tab) => tab.tabId === id),
    showTab: (id) => activateTab(state.tabs.findIndex((tab) => tab.tabId === id)),
    openWorkspace(name) {
      const ws = findWorkspace(name);
      if (!ws) throw new Error(`The workspace ${name} is gone.`);
      return openLaunchMenu(workspaceTarget(ws), null);
    },
    openRecent: (dir) => sidebar.openRecent(dir, null),
    actions: () => ACTIONS.filter((one) => !one.hidden && (one.needs !== 'tab' || activeTab())),
    runAction: (id) => runAction(id),
    findFiles: (dir, text) => api.fileFind(dir, text),
    openFile: (dir, path) => review.openFile(dir, path),
    dismissed() {
      // The terminal that had the keyboard closed meanwhile.
      if (document.activeElement === document.body) focusTerminal();
    },
  },
});

/** The start screen's workspaces and actions (startscreen.js). */
const drawStartScreen = createStartScreen({
  root: byId('welcome-columns'),
  run: (id) => run(() => runAction(id)),
  open: (name, node) =>
    run(() => {
      const ws = findWorkspace(name);
      if (ws) return openLaunchMenu(workspaceTarget(ws), node);
    }),
});

/** The taskbar button: how many tabs are waiting, also while the user is in another program. */
const attention = createAttention({
  show: (tabs, flash) => api.showWaiting(tabs, flash).catch((err) => console.error('taskbar', err)),
  flashes: () => state.flashTaskbar,
});

// ---------------------------------------------------------------------------
// Small helpers

function clampFontSize(px) {
  return Math.min(FONT_SIZE.max, Math.max(FONT_SIZE.min, Math.round(px)));
}

function loadFontSize() {
  const saved = Number.parseInt(readStorage(STORAGE.fontSize) ?? '', 10);
  return Number.isFinite(saved) ? clampFontSize(saved) : FONT_SIZE.initial;
}

/** Runs an action from an event handler. Any error ends up in the status bar. */
function run(action) {
  Promise.resolve()
    .then(action)
    .catch((err) => showMessage(errorText(err), 'bad'));
}

/** Calls fn; an error is shown in the status bar instead of breaking the caller. */
function safely(what, fn) {
  try {
    return fn();
  } catch (err) {
    console.error(what, err);
    showMessage(`${what}: ${errorText(err)}`, 'bad');
    return undefined;
  }
}

/** Like safely(), for timers: logs only, so a broken session can't flood the status bar. */
function quietly(fn) {
  try {
    return fn();
  } catch (err) {
    console.error(err);
    return undefined;
  }
}

function sameId(a, b) {
  return a !== null && a !== undefined && String(a) === String(b);
}

// ---------------------------------------------------------------------------
// Overview (workspaces, tools, profiles, ...)

function normalizeOverview(raw) {
  const overview = raw && typeof raw === 'object' ? raw : {};
  const list = (value) => (Array.isArray(value) ? value : []);
  return {
    ...overview,
    workspaces: list(overview.workspaces),
    tools: list(overview.tools),
    profiles: list(overview.profiles),
    icons: list(overview.icons),
    colors: list(overview.colors),
    layouts: list(overview.layouts),
    folders: list(overview.folders),
    tree: list(overview.tree),
    recentDirs: list(overview.recentDirs),
    appearance: overview.appearance && typeof overview.appearance === 'object' ? overview.appearance : {},
  };
}

/** Loads the overview and re-renders what depends on it. Errors go to the status bar. */
async function refreshOverview() {
  const seq = ++state.overviewSeq;
  let overview;
  try {
    overview = normalizeOverview(await api.overview());
  } catch (err) {
    if (seq === state.overviewSeq) showMessage(`Couldn't load workspaces: ${errorText(err)}`, 'bad');
    return;
  }
  // A newer request is on its way; its answer wins.
  if (seq !== state.overviewSeq) return;
  applyOverview(overview);
}

function applyOverview(overview) {
  state.overview = overview;
  if (!state.previewing) applyAppearance(overview.appearance);
  sidebar.update();
  if (syncTabTargets()) renderTabs();
  renderWelcome();

  const configError = overview.configError || null;
  if (configError && configError !== state.configErrorShown) {
    showMessage(`Couldn't read the config file: ${configError}`, 'bad', 20000);
  }
  state.configErrorShown = configError;
}

async function ensureOverview() {
  if (!state.overview) await refreshOverview();
  if (!state.overview) throw new Error("The workspace list couldn't be loaded.");
  return state.overview;
}

function findWorkspace(name) {
  return state.overview?.workspaces.find((ws) => ws.name === name) ?? null;
}

function toolName(id) {
  return state.overview?.tools.find((tool) => tool.id === id)?.name ?? id;
}

function workspaceTarget(ws) {
  return { dir: ws.dir, workspace: ws.name, name: ws.name, symbol: ws.symbol || null, hex: cssColor(ws.hex) };
}

function folderTarget(dir) {
  return { dir, workspace: null, name: folderName(dir), symbol: null, hex: null };
}

/** A folder path to compare: Windows ignores case and takes both slashes. */
function samePath(dir) {
  const path = String(dir).replace(/[\\/]+$/, '');
  return state.overview?.windowsBuild ? path.replaceAll('/', '\\').toLowerCase() : path;
}

/** Whether `dir` is the folder `parent`, or somewhere in it. */
function isInside(dir, parent) {
  const [inner, outer] = [samePath(dir), samePath(parent)];
  return inner === outer || (inner.startsWith(outer) && /[\\/]/.test(inner[outer.length]));
}

/** What a tab opened in `dir` belongs to: the workspace saved for it, else just the folder. */
function targetForDir(dir) {
  const ws = state.overview?.workspaces.find((one) => samePath(one.dir) === samePath(dir));
  return ws ? workspaceTarget(ws) : folderTarget(dir);
}

/** Tabs show the workspace's current icon and color (they may have been edited). True if any changed. */
function syncTabTargets() {
  let changed = false;
  for (const tab of state.tabs) {
    const ws = tab.target.workspace ? findWorkspace(tab.target.workspace) : null;
    if (!ws) continue;
    const symbol = ws.symbol || null;
    const hex = cssColor(ws.hex);
    if (tab.target.symbol !== symbol || tab.target.hex !== hex) {
      tab.target.symbol = symbol;
      tab.target.hex = hex;
      changed = true;
    }
  }
  return changed;
}

/** After a rename, tabs opened in the workspace follow the new name. */
function renameTabTargets(oldName, newName) {
  for (const tab of state.tabs) {
    if (tab.target.workspace !== oldName) continue;
    tab.target.workspace = newName;
    if (tab.target.name === oldName) tab.target.name = newName;
    for (const pane of tab.panes) pane.session?.setWorkspace(newName);
  }
}

/** After saved commands got other names ([{ from, to }]), tabs that run them follow, so that Enter finds them. */
function renameTabCommands(workspace, renamed) {
  const names = new Map(renamed.map(({ from, to }) => [from, to]));
  const follow = (launch) =>
    launch?.kind === 'command' && names.has(launch.name) ? { ...launch, name: names.get(launch.name) } : launch;
  for (const tab of state.tabs) {
    if (tab.target.workspace !== workspace) continue;
    for (const pane of tab.panes) {
      pane.launch = follow(pane.launch);
      pane.before = follow(pane.before);
      if (pane.launch) pane.session?.setLaunch(pane.launch);
    }
  }
}

/** The folder `dir` was saved as the workspace `name`: tabs that are open in it belong to that now. */
function adoptTabs(dir, name) {
  for (const tab of state.tabs) {
    if (tab.target.workspace || tab.target.dir !== dir) continue;
    tab.target.workspace = name;
    tab.target.name = name;
  }
  syncTabTargets();
  renderTabs();
}

/** A workspace whose folder is gone can't start anything: say so instead. */
function folderMissing(target) {
  const ws = target.workspace ? findWorkspace(target.workspace) : null;
  if (!ws || ws.exists !== false) return false;
  showMessage(
    `The folder of ${ws.name} doesn't exist anymore: ${ws.dir}. Edit the workspace (F2) to choose another one.`,
    'warn',
  );
  return true;
}

// ---------------------------------------------------------------------------
// Menus

function menuItem({ label, value, detail, keys, disabled, danger, icon, separatorBefore, heading }) {
  const item = { label, value };
  if (keys) item.keys = keys;
  if (danger) item.danger = true;
  if (heading) item.heading = heading;
  if (detail) item.detail = detail;
  if (disabled) item.disabled = true;
  if (icon) item.icon = icon;
  if (separatorBefore) item.separatorBefore = true;
  return item;
}

function workspaceIcon(ws) {
  if (!ws.symbol) return null;
  const hex = cssColor(ws.hex);
  return hex ? { symbol: ws.symbol, hex } : { symbol: ws.symbol };
}

/** Not a launch yet: which saved session is asked next (resumeSaved). */
const RESUME = Object.freeze({ kind: 'resume' });

function resumeItem() {
  return menuItem({ label: 'Resume…', value: RESUME, detail: 'a saved session', separatorBefore: true });
}

/**
 * The Open menu's items: Shell, each tool, each profile, each command saved in the workspace
 * `ws` (null for a folder without one), and RESUME. The other values are `launch` objects.
 */
function launchItems(overview, ws) {
  const items = [menuItem({ label: 'Shell', detail: overview.shell, value: { kind: 'shell' } })];
  overview.tools.forEach((tool, index) => {
    items.push(
      menuItem({
        label: tool.name || tool.id,
        value: { kind: 'tool', tool: tool.id, profile: null },
        detail: tool.installed ? '' : 'not installed',
        disabled: !tool.installed,
        separatorBefore: index === 0,
      }),
    );
  });
  overview.profiles.forEach((profile, index) => {
    items.push(
      menuItem({
        label: `${toolName(profile.tool)} · profile ${profile.name}`,
        value: { kind: 'tool', tool: profile.tool, profile: profile.name },
        detail: profile.installed ? '' : 'not installed',
        disabled: !profile.installed,
        separatorBefore: index === 0,
      }),
    );
  });
  ws?.commands.forEach((command, index) => {
    items.push(
      menuItem({
        label: command.name,
        value: { kind: 'command', name: command.name },
        detail: command.value,
        separatorBefore: index === 0,
      }),
    );
  });
  items.push(resumeItem());
  return items;
}

/** The Open menu for a workspace or folder. Resolves to true when something was opened. */
async function openLaunchMenu(target, anchor) {
  const overview = await ensureOverview();
  if (folderMissing(target)) return false;
  const ws = target.workspace ? findWorkspace(target.workspace) : null;
  const items = launchItems(overview, ws);
  if (ws?.hasLayout) {
    const { info, panes } = savedLayout(ws);
    items[0].separatorBefore = true;
    items.unshift(
      menuItem({
        label: 'Saved layout',
        detail: `${info.name} · ${panes.map(launchLabel).join(', ')}`,
        value: { saved: ws.name },
      }),
    );
  }
  const choice = await showMenu({ anchor, title: target.name, subtitle: target.dir, items });
  if (!choice) return false;
  if (choice === RESUME) return resumeSaved(target);
  if (choice.saved) await openSavedLayout(choice.saved);
  else await openTab(target, choice);
  return true;
}

/**
 * "+" in the tab bar: what to run right here, where the user is, in one step. Or somewhere else, a workspace or a
 * folder, and then its Open menu.
 */
async function newSessionMenu(anchor) {
  const overview = await ensureOverview();
  const here = hereTarget(overview);
  const ws = here.workspace ? findWorkspace(here.workspace) : null;
  const items =
    ws?.exists === false
      ? [resumeItem()]
      : launchItems(overview, ws)
          .filter((item) => !item.disabled) // what isn't installed only makes this list longer
          .map((item) => ({ ...item, value: item.value === RESUME ? RESUME : { here: item.value } }));
  items.push(
    menuItem({ label: 'Choose a folder…', value: { pick: true }, keys: action('open-folder').keys, heading: 'Somewhere else', separatorBefore: true }),
  );
  overview.recentDirs.slice(0, RECENT_SHOWN).forEach((recent, index) => {
    items.push(
      menuItem({
        label: recent.name || recent.dir,
        value: { dir: recent.dir },
        detail: recent.exists === false ? 'folder not found' : recent.dir,
        disabled: recent.exists === false,
        separatorBefore: index === 0,
      }),
    );
  });
  overview.workspaces.forEach((ws, index) => {
    items.push(
      menuItem({
        label: ws.name,
        value: { workspace: ws.name },
        detail: ws.exists ? ws.dir : 'folder not found',
        icon: workspaceIcon(ws),
        separatorBefore: index === 0,
      }),
    );
  });
  const choice = await showMenu({ anchor, title: `New session in ${here.name}`, subtitle: here.dir, items });
  if (!choice) return;
  if (choice === RESUME) {
    await resumeSaved(here);
    return;
  }
  if (choice.here) {
    await openTab(here, choice.here);
    return;
  }

  let target;
  if (choice.pick) {
    const dir = await api.pickFolder(overview.startDir || null);
    if (!dir) return;
    target = folderTarget(dir);
  } else if (choice.dir) {
    target = folderTarget(choice.dir);
  } else {
    const ws = findWorkspace(choice.workspace);
    if (!ws) throw new Error(`The workspace ${choice.workspace} is gone.`);
    target = workspaceTarget(ws);
  }
  await openLaunchMenu(target, anchor);
}

/** Where the user is: the tab in front, else the selected workspace, else where the window started. */
function hereTarget(overview) {
  const ws = findWorkspace(sidebar.selectedWorkspace());
  return activeTab()?.target ?? (ws ? workspaceTarget(ws) : folderTarget(overview.startDir));
}

/**
 * Resume…: the user picks a saved session of `target`'s directory, or of another one, and it goes on in a new tab or
 * in the empty `pane`. `only`: the CLI whose saved sessions the list starts with. Resolves to true when something was
 * opened.
 */
async function resumeSaved(target, pane = null, only = null) {
  const picked = await pickSavedSession({ api, dir: target.dir, name: target.name, only });
  if (!picked) return false;
  // Several workspaces can have one directory: then it stays with the one it was picked from.
  const where = samePath(picked.dir) === samePath(target.dir) ? target : targetForDir(picked.dir);
  if (pane) await startPaneFromPicker(pane, picked.launch, where);
  else await openTab(where, picked.launch);
  return true;
}

// ---------------------------------------------------------------------------
// Opening any folder (without saving it as a workspace)

/** "Open folder" / Ctrl+Shift+O: pick a folder on disk, then what to run there. */
async function openFolder(anchor = null) {
  const overview = await ensureOverview();
  const dir = await api.pickFolder(activeTab()?.target.dir ?? overview.startDir ?? null);
  if (!dir) return;
  const at = anchor ?? (state.sidebarHidden ? dom.newTab : dom.openFolder);
  await openLaunchMenu(folderTarget(dir), at);
}

// ---------------------------------------------------------------------------
// Settings (window backdrop and opacity, default folder color, the taskbar button)

/** Show a look: the backdrop's see-through background at `opacity` percent. */
function applyAppearance(appearance) {
  const backdrop = ['mica', 'acrylic'].includes(appearance?.backdrop) ? appearance.backdrop : 'none';
  const opacity = backdrop === 'none' ? 100 : Math.min(100, Math.max(5, Number(appearance?.opacity) || 100));
  const alpha = opacity / 100;
  document.documentElement.style.setProperty('--alpha', String(alpha));
  const seeThrough = alpha < 1;
  document.body.classList.toggle('see-through', seeThrough);
  document.body.dataset.backdrop = backdrop;
  setSeeThrough(seeThrough);
}

async function openSettings() {
  const overview = await ensureOverview();
  const saved = overview.appearance ?? {};
  const savedBackdrop = saved.backdrop ?? 'none';
  const savedTheme = themeChoice();
  let previewed = savedBackdrop;
  state.previewing = true;
  let ok = false;
  let editShared = null; // the shared files open once Settings is closed: 'save' or 'close'
  try {
    ok = await settingsDialog({
      overview,
      flash: state.flashTaskbar,
      theme: savedTheme,
      preview: ({ backdrop, opacity, theme: choice }) => {
        setTheme(choice);
        applyAppearance({ backdrop, opacity });
        if (backdrop !== previewed) {
          previewed = backdrop;
          api.previewBackdrop(backdrop).catch((err) => showMessage(`Couldn't show ${backdrop}: ${errorText(err)}`, 'bad'));
        }
      },
      openSync: async (unsaved) => {
        editShared = null;
        if (!(await configSyncDialog({ api }))) return null;
        if (!unsaved) return (editShared = 'close');
        editShared = await choiceDialog({
          title: 'Settings',
          message: 'You changed something in Settings that is not saved yet.',
          choices: [
            { label: 'Save', title: 'Save the settings, then open the shared files', value: 'save' },
            { label: "Don't save", title: 'Put the old settings back, then open the shared files', value: 'close' },
          ],
        });
        return editShared;
      },
      save: async ({ flash, theme: choice, ...appearance }) => {
        await api.saveAppearance(appearance);
        // Only this window needs to know these two, so they aren't in config.toml.
        setTheme(choice, { remember: true });
        state.flashTaskbar = flash;
        writeStorage(STORAGE.flashTaskbar, String(flash));
      },
    });
  } finally {
    state.previewing = false;
  }
  if (!ok) {
    setTheme(savedTheme);
    applyAppearance(saved);
    if (previewed !== savedBackdrop) {
      api.previewBackdrop(savedBackdrop).catch((err) => console.warn('backdrop', err));
    }
  } else {
    await refreshOverview();
    showMessage('Saved settings.', 'good');
  }
  // Not after Cancel, when the settings couldn't be saved first.
  if (editShared === 'close' || (editShared === 'save' && ok)) await editSharedFiles();
}

/** The theme is in another module; what isn't drawn by the style sheets follows it here. */
function followTheme() {
  setTerminalTheme(theme());
  // Mica and Acrylic have a dark and a light look of their own.
  api.windowTheme(theme() === 'light').catch((err) => console.warn('theme', err));
}

/** The shared files of config sync in Files: in the tab that is open in their folder, or in a new one. */
async function editSharedFiles() {
  const dir = await api.syncSharedFiles();
  const open = state.tabs.findIndex((tab) => samePath(tab.target.dir) === samePath(dir));
  if (open >= 0) activateTab(open);
  else await openTab(targetForDir(dir), SHELL);
  review.show('files');
}

// ---------------------------------------------------------------------------
// Finding

/** Ctrl+Shift+F: find in the output of the terminal that has the keyboard, or else search the sidebar. */
function find(target) {
  const pane = activeTab()?.panes.find((pane) => pane.session && pane.content.contains(target));
  if (pane) pane.session.find();
  else sidebar.focusSearch();
}

// The open tabs, each as a row under its workspace (or under its recent folder): what runs there and how it stands,
// one click away. Not while searching: that list is what the search found.

// Dragging workspaces and folders onto folders (or onto empty space: the top level).

// ---------------------------------------------------------------------------
// Tabs and panes
//
// A tab shows 1-4 panes in one of the preset layouts. A pane is either empty
// (a picker: a shell, a CLI or a profile, chosen by the user) or runs one
// TerminalSession. Panes are numbered left to right, top to bottom; in
// 'main-side' pane 1 is the big one on the left.

const ONE_PANE = { id: 'single', name: '1 pane', panes: 1 };
const SPLIT = { min: 0.15, max: 0.85, even: 0.5 };
const PANE_GAP = 6; // px between panes (each pane is a rounded box)
const SHELL = Object.freeze({ kind: 'shell' });

/** The backend's layouts, in menu order: { id, name, panes }. `layoutGeometry` says where their panes go. */
const allLayouts = () => state.overview?.layouts ?? [];

/** A layout by id. An unknown one is one pane. */
const layoutInfo = (id) => allLayouts().find((layout) => layout.id === id) ?? ONE_PANE;

function isLaunch(value) {
  if (value?.kind === 'command') return typeof value.name === 'string';
  return Boolean(value) && (value.kind === 'shell' || (value.kind === 'tool' && typeof value.tool === 'string'));
}

/** A workspace's saved layout and what each pane runs (shells where nothing valid is saved). */
function savedLayout(ws) {
  const info = layoutInfo(ws.layout);
  const saved = Array.isArray(ws.panes) ? ws.panes : [];
  const panes = Array.from({ length: info.panes }, (_, i) => (isLaunch(saved[i]) ? saved[i] : SHELL));
  return { info, panes };
}

const rect = (l, t, w, h) => ({ l, t, w, h });

/** Pane rectangles (fractions of the tab) and dividers for a layout split at x / y. */
function layoutGeometry(id, x, y) {
  switch (id) {
    case 'columns':
      return { rects: [rect(0, 0, x, 1), rect(x, 0, 1 - x, 1)], dividers: [{ axis: 'x', from: 0, to: 1 }] };
    case 'rows':
      return { rects: [rect(0, 0, 1, y), rect(0, y, 1, 1 - y)], dividers: [{ axis: 'y', from: 0, to: 1 }] };
    case 'main-side':
      return {
        rects: [rect(0, 0, x, 1), rect(x, 0, 1 - x, y), rect(x, y, 1 - x, 1 - y)],
        dividers: [
          { axis: 'x', from: 0, to: 1 },
          { axis: 'y', from: x, to: 1 },
        ],
      };
    case 'grid':
      return {
        rects: [rect(0, 0, x, y), rect(x, 0, 1 - x, y), rect(0, y, x, 1 - y), rect(x, y, 1 - x, 1 - y)],
        dividers: [
          { axis: 'x', from: 0, to: 1 },
          { axis: 'y', from: 0, to: 1 },
        ],
      };
    default:
      return { rects: [rect(0, 0, 1, 1)], dividers: [] };
  }
}

const pct = (fraction) => `${(fraction * 100).toFixed(4)}%`;

/** Positions a pane, leaving PANE_GAP between it and its neighbors. */
function placeRect(node, r) {
  const half = PANE_GAP / 2;
  const left = r.l > 0.001 ? half : 0;
  const right = r.l + r.w < 0.999 ? half : 0;
  const top = r.t > 0.001 ? half : 0;
  const bottom = r.t + r.h < 0.999 ? half : 0;
  node.style.left = `calc(${pct(r.l)} + ${left}px)`;
  node.style.top = `calc(${pct(r.t)} + ${top}px)`;
  node.style.width = `calc(${pct(r.w)} - ${left + right}px)`;
  node.style.height = `calc(${pct(r.h)} - ${top + bottom}px)`;
}

/** Moves panes and dividers to the tab's current split (no rebuild: a drag keeps its divider). */
function placeLayout(tab) {
  const { rects, dividers } = layoutGeometry(tab.layout, tab.split.x, tab.split.y);
  tab.panes.forEach((pane, i) => placeRect(pane.box, rects[i] ?? rect(0, 0, 1, 1)));
  tab.dividers.forEach((node, i) => {
    const divider = dividers[i];
    if (!divider) return;
    const at = pct(tab.split[divider.axis]);
    if (divider.axis === 'x') {
      node.style.left = at;
      node.style.top = pct(divider.from);
      node.style.height = pct(divider.to - divider.from);
    } else {
      node.style.top = at;
      node.style.left = pct(divider.from);
      node.style.width = pct(divider.to - divider.from);
    }
  });
}

/** After the layout or the set of panes changed: dividers, pane headers, positions. */
function buildLayout(tab) {
  for (const node of tab.dividers) node.remove();
  const { dividers } = layoutGeometry(tab.layout, tab.split.x, tab.split.y);
  tab.dividers = dividers.map(({ axis }) => {
    const node = el('div', `pane-divider ${axis}`);
    node.title = 'Drag to resize. Double-click for even sizes.';
    node.addEventListener('pointerdown', (event) => onDividerDown(event, tab, axis));
    node.addEventListener('dblclick', () => {
      tab.split[axis] = SPLIT.even;
      placeLayout(tab);
      fitTab(tab);
      focusPane(tab, tab.focus);
    });
    tab.view.append(node);
    return node;
  });
  const multi = tab.panes.length > 1;
  tab.view.classList.toggle('multi', multi);
  paintHost();
  for (const pane of tab.panes) {
    quietly(() => pane.session?.setCloseLabel(multi ? 'Close pane' : 'Close tab'));
    paintPaneHeader(pane);
  }
  paintPaneFocus(tab);
  placeLayout(tab);
}

function onDividerDown(event, tab, axis) {
  if (event.button !== 0) return;
  event.preventDefault();
  const node = event.currentTarget;
  node.setPointerCapture(event.pointerId);
  node.classList.add('dragging');
  const box = tab.view.getBoundingClientRect();
  const move = (e) => {
    const fraction = axis === 'x' ? (e.clientX - box.left) / box.width : (e.clientY - box.top) / box.height;
    if (!Number.isFinite(fraction)) return;
    tab.split[axis] = Math.min(SPLIT.max, Math.max(SPLIT.min, fraction));
    placeLayout(tab);
    fitTabSoon(tab);
  };
  const end = () => {
    node.classList.remove('dragging');
    node.removeEventListener('pointermove', move);
    node.removeEventListener('pointerup', end);
    node.removeEventListener('pointercancel', end);
    fitTab(tab);
    focusPane(tab, tab.focus);
  };
  node.addEventListener('pointermove', move);
  node.addEventListener('pointerup', end);
  node.addEventListener('pointercancel', end);
}

function createTabView(tab) {
  const view = el('div', 'tab-view');
  view.hidden = true;
  if (tab.target.hex) view.style.setProperty('--ws-color', tab.target.hex);
  // Clicking into a pane (or tabbing into it) makes it the focused pane.
  view.addEventListener('focusin', (event) => {
    // While a layout starts, each new terminal grabs focus; pane 1 gets it once all are up.
    if (tab.opening) return;
    const index = paneIndexOf(tab, event.target);
    if (index >= 0 && index !== tab.focus) {
      tab.focus = index;
      afterPaneFocus(tab);
    }
  });
  view.addEventListener('mousedown', (event) => {
    const header = event.target instanceof Element ? event.target.closest('.pane-header') : null;
    if (!header) return;
    event.preventDefault(); // focus stays in the terminal; focusPane() moves it
    if (event.target.closest('.pane-close')) return;
    const index = paneIndexOf(tab, header);
    if (index >= 0) focusPane(tab, index);
  });
  view.addEventListener('dblclick', (event) => {
    const pane = headerPane(tab, event.target);
    if (pane && !event.target.closest('.pane-close')) startRename('pane', pane);
  });
  view.addEventListener('contextmenu', (event) => {
    const pane = headerPane(tab, event.target);
    if (!pane) return;
    event.preventDefault();
    run(() => paneMenu(pane, { x: event.clientX, y: event.clientY }));
  });
  dom.terminalHost.append(view);
  return view;
}

/** The pane whose header `node` is in, or null. */
function headerPane(tab, node) {
  const header = node instanceof Element ? node.closest('.pane-header') : null;
  const index = header ? paneIndexOf(tab, header) : -1;
  return index >= 0 ? tab.panes[index] : null;
}

/** Right-click on a pane header: rename the pane, or close it. */
async function paneMenu(pane, at) {
  const tab = pane.tab;
  const index = tab.panes.indexOf(pane);
  const items = [menuItem({ label: 'Rename pane…', value: 'rename' })];
  if (pane.name) items.push(menuItem({ label: 'Use the automatic name', value: 'auto' }));
  items.push(menuItem({ label: 'Close pane', value: 'close', separatorBefore: true }));
  const choice = await showMenu({ anchor: at, title: `Pane ${index + 1}: ${paneText(pane)}`, subtitle: tab.target.dir, items });
  if (!state.tabs.includes(tab) || !tab.panes.includes(pane)) return;
  if (choice === 'rename') startRename('pane', pane);
  else if (choice === 'auto') clearName('pane', pane);
  else if (choice === 'close') await closePane(pane);
}

function paneIndexOf(tab, node) {
  const box = node instanceof Element ? node.closest('.split-pane') : null;
  return box ? tab.panes.findIndex((pane) => pane.box === box) : -1;
}

/** An empty pane box with its header (shown in split tabs only). */
function createPane(tab) {
  const box = el('div', 'split-pane');
  const header = el('div', 'pane-header');
  const close = el('button', 'pane-close icon-button', '×');
  close.type = 'button';
  close.tabIndex = -1;
  close.title = 'Close this pane';
  header.append(
    el('span', 'pane-number'),
    el('span', 'pane-label'),
    el('span', 'pane-title'),
    el('span', 'pane-badge'),
    close,
  );
  box.append(header);
  tab.view.append(box);
  const pane = {
    tab,
    box,
    header,
    content: null,
    pickerTitle: null,
    session: null,
    launch: null,
    // In a reopened tab: the CLI that ran here, first in the list. Nothing starts it but the user.
    before: null,
    // Also in a reopened tab: the CLI whose saved sessions come before that, as Resume….
    resumeFrom: null,
    programTitle: '',
    // The name the user gave the pane ('' = none). It stays when what runs in the pane changes.
    name: '',
    error: '',
  };
  close.addEventListener('click', () => run(() => closePane(pane)));
  return pane;
}

/** "Shell", "Claude Code", "Claude Code · work", a saved command's name, or "Empty". */
function paneLabel(pane) {
  const launch = pane.launch;
  if (!launch) return 'Empty';
  if (launch.kind === 'command') return launch.name;
  if (launch.kind !== 'tool') return 'Shell';
  const name = toolName(launch.tool);
  return launch.profile ? `${name} · ${launch.profile}` : name;
}

// A Windows path to a program, as shells put in their titles: "C:\WINDOWS\system32\cmd.exe".
// Group 2 is the file name without ".exe". Lazy, so the first ".exe" ends it.
const EXE_PATH = /(^|[^A-Za-z0-9])[A-Za-z]:[\\/](?:[^\\/:*?"<>|]*?[\\/])*?([^\\/:*?"<>|]+?)\.exe(?![A-Za-z0-9])/gi;

/**
 * A program's own title (OSC 0/2), shortened for a tab: paths to programs become
 * their names and runs of spaces one space, so "C:\WINDOWS\system32\cmd.exe - ping  x"
 * reads "cmd - ping x". Same rules as `tidy_title` in src/tui/app.rs.
 */
function tidyTitle(title) {
  return String(title ?? '')
    .replace(EXE_PATH, '$1$2')
    .replace(/\s+/g, ' ')
    .trim();
}

// The title Windows gives a program that sets none: its own path.
const ONLY_A_PATH = /^[A-Za-z]:[\\/][^:*?"<>|]*\.exe$/i;

/** What the pane's program says it's doing (its title, tidied), or ''. */
function paneProgramTitle(pane) {
  const title = pane.programTitle || quietly(() => pane.session?.title) || '';
  // A saved command has a name, which says more than the path of the shell it runs in.
  if (pane.launch?.kind === 'command' && ONLY_A_PATH.test(title)) return '';
  return tidyTitle(title);
}

/** The pane in a few words: its name, else its program's title, else what was started ("claude:work", "dev"). */
function paneText(pane) {
  const { name, launch } = pane;
  return name || paneProgramTitle(pane) || (launch?.kind === 'command' ? launch.name : launch ? launchLabel(launch) : 'empty');
}

function paintPaneHeader(pane) {
  const index = pane.tab.panes.indexOf(pane);
  pane.header.querySelector('.pane-number').textContent = String(index + 1);
  const label = pane.name || paneLabel(pane);
  const program = paneProgramTitle(pane);
  setText(pane.header.querySelector('.pane-label'), label);
  setText(pane.header.querySelector('.pane-title'), program && program !== label ? program : '');
  const lines = [pane.name ? `${pane.name} (${paneLabel(pane)})` : label];
  if (program) lines.push(program);
  lines.push('Double-click to rename');
  setTip(pane.header, lines.join('\n'));
  if (pane.pickerTitle) pane.pickerTitle.textContent = pane.tab.panes.length > 1 ? `Pane ${index + 1}` : 'Empty';
}

/** Around a split tab there is no card: each of its panes is one. */
function paintHost() {
  dom.terminalHost.classList.toggle('split', (activeTab()?.panes.length ?? 0) > 1);
}

function paintPaneFocus(tab) {
  const multi = tab.panes.length > 1;
  tab.panes.forEach((pane, i) => pane.box.classList.toggle('focused', multi && i === tab.focus));
}

/** The focused pane changed (or was confirmed): highlight it and mark it seen. */
function afterPaneFocus(tab) {
  paintPaneFocus(tab);
  updateBadges();
  paintTabTitle(tab); // a split tab is named after its focused pane
}

/** Makes pane `index` the tab's focused pane and puts the keyboard there (if the tab is showing). */
function focusPane(tab, index) {
  const pane = tab.panes[index];
  if (!pane) return;
  tab.focus = index;
  afterPaneFocus(tab);
  if (activeTab() !== tab || isDialogOpen()) return;
  if (pane.session) quietly(() => pane.session.focus());
  else pane.content?.focus({ preventScroll: true });
}

/** Ends the pane's session (if any) and removes what it showed. */
function dropPaneContent(pane) {
  const session = pane.session;
  pane.session = null;
  if (session) safely('Closing a session', () => session.close());
  if (pane.content) pane.content.remove();
  pane.content = null;
  pane.pickerTitle = null;
  pane.launch = null;
  pane.programTitle = '';
}

/** An empty pane: the user picks what runs in it (nothing starts on its own). */
function showPicker(pane) {
  dropPaneContent(pane);
  const tab = pane.tab;
  const picker = el('div', 'pane-picker');
  picker.tabIndex = -1;
  const title = el('div', 'pane-picker-title');
  pane.pickerTitle = title;
  picker.append(title, el('div', 'pane-picker-subtitle', `What should run here, in ${tab.target.name}?`));
  if (pane.error) picker.append(el('div', 'pane-picker-error', pane.error));

  const list = el('div', 'pane-picker-list');
  pickerItems(pane).forEach((item, i) => {
    const button = el('button', item.separatorBefore ? 'pane-choice separated' : 'pane-choice');
    button.type = 'button';
    button.disabled = Boolean(item.disabled);
    button.append(
      el('kbd', 'pane-choice-key', i < 9 ? String(i + 1) : ''),
      el('span', 'pane-choice-label', item.label),
      el('span', 'pane-choice-detail', item.detail ?? ''),
    );
    button.addEventListener('click', () =>
      run(() => (item.value === RESUME ? resumeSaved(tab.target, pane, item.only) : startPaneFromPicker(pane, item.value))),
    );
    list.append(button);
  });
  picker.append(list);
  picker.addEventListener('keydown', (event) => onPickerKey(event, list));
  pane.box.append(picker);
  pane.content = picker;
  paintPaneHeader(pane);
}

/**
 * What an empty pane offers: the Open menu's items, with the CLI or command that ran in a reopened pane first. Before
 * a CLI comes Resume…, for its own saved sessions.
 */
function pickerItems(pane) {
  const items = paneLaunches(pane);
  const at = beforeIn(items, pane);
  if (at > 0) {
    const [ran] = items.splice(at, 1);
    if (ran.separatorBefore && items[at]) items[at].separatorBefore = true;
    items[0].separatorBefore = true;
    items.unshift({ ...ran, separatorBefore: false, detail: ran.detail || 'ran here' });
  }
  const tool = pane.resumeFrom ? state.overview?.tools.find(({ id }) => id === pane.resumeFrom) : null;
  if (tool?.installed) {
    items.splice(items.findIndex((item) => item.value === RESUME), 1);
    if (at < 0) items[0].separatorBefore = true;
    items.unshift({ ...resumeItem(), separatorBefore: false, detail: `saved by ${tool.name}`, only: tool });
  }
  return items;
}

/** What can run in the pane, in the usual order. */
function paneLaunches({ tab }) {
  const { workspace } = tab.target;
  return launchItems(state.overview ?? normalizeOverview({}), workspace ? findWorkspace(workspace) : null);
}

/** Where in `items` the CLI or command is that ran in a reopened pane, or -1: a command may have been removed since. */
function beforeIn(items, { before }) {
  return before ? items.findIndex((item) => launchLabel(item.value) === launchLabel(before)) : -1;
}

function onPickerKey(event, list) {
  if (event.ctrlKey || event.altKey || event.metaKey) return;
  const buttons = [...list.querySelectorAll('.pane-choice')];
  const enabled = buttons.filter((button) => !button.disabled);
  const digit = /^[1-9]$/.test(event.key) ? Number(event.key) : 0;
  if (digit) {
    const button = buttons[digit - 1];
    if (button && !button.disabled) button.click();
    event.preventDefault();
    return;
  }
  if (!enabled.length) return;
  const at = enabled.indexOf(document.activeElement);
  let next = null;
  if (event.key === 'ArrowDown') next = enabled[(at + 1) % enabled.length];
  else if (event.key === 'ArrowUp') next = enabled[at <= 0 ? enabled.length - 1 : at - 1];
  else if (event.key === 'Home') next = enabled[0];
  else if (event.key === 'End') next = enabled[enabled.length - 1];
  if (!next) return;
  event.preventDefault();
  next.focus();
}

/**
 * Starts `launch` in the pane (the pane must be showing, so it can be measured).
 * `target`: where, when that isn't the tab's (a saved session of another directory).
 * On failure the pane becomes a picker that says why, and this rejects.
 */
async function startPane(pane, launch, target = pane.tab.target) {
  const tab = pane.tab;
  dropPaneContent(pane);
  pane.error = '';
  const content = el('div', 'terminal-pane');
  pane.box.append(content);
  pane.content = content;
  pane.launch = launch;
  let session;
  try {
    session = new TerminalSession({
      api,
      pane: content,
      dir: target.dir,
      workspace: target.workspace,
      launch,
      fontSize: state.fontSize,
      windowsBuild: state.overview?.windowsBuild ?? null,
      closeLabel: tab.panes.length > 1 ? 'Close pane' : 'Close tab',
      onExit: (code) => onPaneExit(pane, code),
      onCloseRequest: () => run(() => closePane(pane, { ask: false })),
      onTitle: (title) => onPaneTitle(pane, title),
      // The keyboard stays in the terminal.
      onOpenFile: ({ path, line, column }) => run(() => review.openFile(tab.target.dir, path, { line, column, focus: false })),
      onWebAddress: (text, at) => run(() => showWebAddress({ api, text, at, message: showMessage })),
    });
  } catch (err) {
    failPane(pane, launch, err);
    throw err;
  }
  pane.session = session;
  paintPaneHeader(pane);
  renderTabs();

  try {
    await session.start();
  } catch (err) {
    if (tab.closed || pane.session !== session) return;
    failPane(pane, launch, err);
    throw err;
  }
  if (tab.closed || pane.session !== session) {
    // Closed while it was starting: make sure the new session ends too.
    quietly(() => session.close());
    return;
  }
  deliverPendingExits();
}

function failPane(pane, launch, err) {
  dropPaneContent(pane);
  pane.error = `Couldn't start ${launchLabel(launch)}: ${errorText(err)}`;
  showPicker(pane);
  renderTabs();
}

async function startPaneFromPicker(pane, launch, target = pane.tab.target) {
  const tab = pane.tab;
  // Not into a pane that has something by now: that would end it.
  if (!state.tabs.includes(tab) || !tab.panes.includes(pane) || pane.session || folderMissing(target)) return;
  if (tab.panes.length === 1 && target !== tab.target) {
    // The whole tab is this pane, so it belongs where that runs.
    tab.target = { ...target };
    refreshGit();
  }
  const mayFocus = askFocus();
  try {
    await startPane(pane, launch, target);
  } catch {
    return; // the pane shows why
  }
  if (activeTab() === tab && tab.panes[tab.focus] === pane && !isDialogOpen() && mayFocus()) quietly(() => pane.session?.focus());
  if (target.workspace) run(refreshOverview);
}

/** Closes one pane of a split tab (it becomes empty); in a one-pane tab, closes the tab. */
async function closePane(pane, { ask = true } = {}) {
  const tab = pane.tab;
  if (!state.tabs.includes(tab) || !tab.panes.includes(pane)) return;
  if (tab.panes.length === 1) {
    await closeTab(tab, { ask });
    return;
  }
  if (ask && paneRunning(pane)) {
    const ok = await confirmDialog({
      title: 'End session',
      message: `End ${tab.target.name}: ${paneText(pane)} in pane ${tab.panes.indexOf(pane) + 1}? It's still running.`,
      confirmLabel: 'End',
      danger: true,
    });
    if (!ok || !tab.panes.includes(pane)) return;
  }
  pane.error = '';
  pane.before = null;
  pane.resumeFrom = null;
  showPicker(pane);
  renderTabs();
  if (activeTab() === tab && tab.panes[tab.focus] === pane) focusPane(tab, tab.focus);
}

/** Switches a tab to another layout. Extra panes are added empty; dropped ones end (after asking). */
async function setTabLayout(tab, id) {
  const info = layoutInfo(id);
  if (!state.tabs.includes(tab) || info.id === tab.layout) return;

  const extra = tab.panes.length - info.panes;
  if (extra > 0) {
    // Drop empty panes first, then ended ones, then the last ones.
    const rank = (pane) => (!pane.session ? 0 : paneRunning(pane) ? 2 : 1);
    const drop = [...tab.panes]
      .sort((a, b) => rank(a) - rank(b) || tab.panes.indexOf(b) - tab.panes.indexOf(a))
      .slice(0, extra);
    const running = drop.filter(paneRunning);
    if (running.length) {
      const names = running.map(paneText).join(', ');
      const ok = await confirmDialog({
        title: 'Change layout',
        message:
          `"${info.name}" has room for ${plural(info.panes, 'pane')}, so this ends ` +
          `${running.length === 1 ? 'a running session' : `${running.length} running sessions`}: ${names}.`,
        confirmLabel: 'End and change',
        danger: true,
      });
      if (!ok || !state.tabs.includes(tab) || info.id === tab.layout) return;
    }
    const focused = tab.panes[tab.focus];
    for (const pane of drop) {
      cancelRenameIn(tab, pane);
      dropPaneContent(pane);
      pane.box.remove();
    }
    tab.panes = tab.panes.filter((pane) => !drop.includes(pane));
    tab.focus = Math.max(0, tab.panes.indexOf(focused));
  }

  const firstNew = tab.panes.length;
  while (tab.panes.length < info.panes) {
    const pane = createPane(tab);
    tab.panes.push(pane);
    showPicker(pane);
  }
  if (tab.panes.length > firstNew) tab.focus = firstNew; // ready to pick what runs there
  tab.layout = info.id;
  buildLayout(tab);
  renderTabs();
  requestAnimationFrame(() => {
    fitTab(tab);
    focusPane(tab, tab.focus);
  });
}

/** Saves the tab's layout, and what each pane runs or waits with, as its workspace's layout. */
async function saveTabLayout(tab) {
  const ws = tab.target.workspace ? findWorkspace(tab.target.workspace) : null;
  if (!ws) throw new Error('This tab is not in a workspace.');
  const waitsWith = (pane) => (beforeIn(paneLaunches(pane), pane) < 0 ? null : pane.before);
  const panes = tab.panes.map((pane) => savedLaunch(pane.launch ?? waitsWith(pane) ?? SHELL));
  await api.saveWorkspace({
    original: ws.name,
    name: ws.name,
    dir: ws.dir,
    folder: ws.folder ?? null,
    icon: ws.icon ?? null,
    color: ws.color ?? null,
    layout: tab.layout,
    panes,
  });
  await refreshOverview();
  showMessage(
    `Saved the layout of ${ws.name}: ${panes.map(launchLabel).join(', ')}. Double-click ${ws.name} to open it.`,
    'good',
  );
}

/** Layout button / Ctrl+Shift+L: change the active tab's layout, even sizes, or save it. */
async function layoutMenu(anchor) {
  const tab = activeTab();
  if (!tab) {
    showMessage('Open a session first (Ctrl+Shift+T), then pick a layout for its tab.', 'info');
    return;
  }
  const items = allLayouts().map((layout) =>
    menuItem({ label: layout.name, value: { layout: layout.id }, detail: layout.id === tab.layout ? 'current' : '' }),
  );
  if (tab.panes.length > 1) items.push(menuItem({ label: 'Even sizes', value: { even: true }, separatorBefore: true }));
  if (tab.target.workspace) {
    items.push(
      menuItem({
        label: `Save as the layout of ${tab.target.workspace}`,
        value: { save: true },
        detail: 'opens like this next time',
        separatorBefore: tab.panes.length <= 1,
      }),
    );
  }
  const choice = await showMenu({ anchor, title: 'Layout', subtitle: tabTitle(tab), items });
  if (!choice || !state.tabs.includes(tab)) return;
  if (choice.layout) {
    await setTabLayout(tab, choice.layout);
  } else if (choice.even) {
    tab.split.x = SPLIT.even;
    tab.split.y = SPLIT.even;
    placeLayout(tab);
    fitTab(tab);
    focusPane(tab, tab.focus);
  } else if (choice.save) {
    await saveTabLayout(tab);
  }
}

/** Alt+Arrow: the neighboring pane in that direction, or -1. */
function paneInDirection(tab, [dx, dy]) {
  const { rects } = layoutGeometry(tab.layout, tab.split.x, tab.split.y);
  const from = rects[tab.focus];
  if (!from) return -1;
  const center = (r) => [r.l + r.w / 2, r.t + r.h / 2];
  const [fx, fy] = center(from);
  let best = -1;
  let bestScore = Infinity;
  rects.forEach((r, i) => {
    if (i === tab.focus || i >= tab.panes.length) return;
    const [cx, cy] = center(r);
    const along = dx ? (cx - fx) * dx : (cy - fy) * dy;
    if (along <= 0.001) return;
    // Only a pane beside this one (overlapping on the other axis); the nearest wins.
    const overlap = dx
      ? Math.min(from.t + from.h, r.t + r.h) - Math.max(from.t, r.t)
      : Math.min(from.l + from.w, r.l + r.w) - Math.max(from.l, r.l);
    if (overlap <= 0.001) return;
    const score = along + Math.abs(dx ? cy - fy : cx - fx) * 0.1;
    if (score < bestScore) {
      bestScore = score;
      best = i;
    }
  });
  return best;
}

// ---- tabs ------------------------------------------------------------------

function activeTab() {
  return state.tabs[state.active] ?? null;
}

function tabFor(element) {
  const id = Number(element.dataset.id);
  return state.tabs.find((tab) => tab.tabId === id) ?? null;
}

function tabElementFor(tab) {
  for (const element of dom.tabs.children) {
    if (element.dataset.id === String(tab.tabId)) return element;
  }
  return null;
}

function paneBySession(id) {
  for (const tab of state.tabs) {
    for (const pane of tab.panes) {
      if (sameId(pane.session?.sessionId, id)) return pane;
    }
  }
  return null;
}

/** Written as `cliws` does: "shell", "claude", "claude:work", "run:dev". */
function launchLabel(launch) {
  if (launch?.kind === 'command') return `run:${launch.name}`;
  if (!launch || launch.kind !== 'tool') return 'shell';
  return launch.profile ? `${launch.tool}:${launch.profile}` : launch.tool;
}

/** What is saved of a launch, in a layout or a remembered tab: its CLI and profile, never which conversation it was. */
function savedLaunch(launch) {
  if (!launch?.resume) return launch;
  const { resume: _id, ...rest } = launch;
  return rest;
}

/** What the tab started: "api: claude", or "api: claude + shell + gemini" for a split tab. */
function tabLaunches(tab) {
  const labels = tab.panes.filter((pane) => pane.launch).map((pane) => launchLabel(pane.launch));
  return `${tab.target.name}: ${labels.length ? labels.join(' + ') : 'empty'}`;
}

/**
 * The tab's name: the one the user gave it, else the workspace and what its
 * focused pane is doing, as the program's own title says ("api: ✳ Fix the login
 * test", "api: cmd - npm test"), or what was started before it sets one ("api: claude").
 */
function tabTitle(tab) {
  if (tab.name) return tab.name;
  const pane = tab.panes[tab.focus] ?? tab.panes[0];
  return `${tab.target.name}: ${pane ? paneText(pane) : 'empty'}`;
}

/** The focused pane's program title, when the tab's name doesn't already show it. */
function hiddenProgramTitle(tab) {
  const pane = tab.panes[tab.focus] ?? tab.panes[0];
  const program = pane ? paneProgramTitle(pane) : '';
  return program && !tabTitle(tab).includes(program) ? program : '';
}

/** The whole name (the tab may cut it), what its program says, what started, the folder, how to rename. */
function tabTooltip(tab) {
  const title = tabTitle(tab);
  const started = tabLaunches(tab);
  const lines = [title, hiddenProgramTitle(tab), started === title ? '' : started, tab.target.dir];
  return [...lines.filter(Boolean), 'Double-click to rename'].join('\n');
}

function paneRunning(pane) {
  return Boolean(quietly(() => pane.session?.running));
}

function isRunning(tab) {
  return tab.panes.some(paneRunning);
}

function tabElement(tab, active) {
  const element = el('div', active ? 'tab active' : 'tab');
  element.setAttribute('role', 'tab');
  element.setAttribute('aria-selected', String(active));
  element.dataset.id = String(tab.tabId);
  if (tab.target.hex) element.style.setProperty('--ws-color', tab.target.hex);
  setTip(element, tabTooltip(tab));

  if (tab.target.symbol) element.append(el('span', 'tab-icon', tab.target.symbol));
  if (tab.panes.length > 1) {
    const mark = el('span', 'tab-layout');
    mark.title = `${layoutInfo(tab.layout).name}`;
    const svg = icon('layout', 'tab-layout-icon');
    if (svg) mark.append(svg);
    element.append(mark);
  }
  const renaming = state.renaming?.target === tab ? state.renaming.input : null;
  element.classList.toggle('renaming', Boolean(renaming));
  const title = el('span', 'tab-title');
  title.append(el('span', 'tab-place'), el('span', 'tab-what'));
  paintTitle(title, tab);
  element.append(el('span', 'tab-badge'), renaming ?? title);

  const close = el('button', 'tab-close icon-button', '×');
  close.type = 'button';
  close.tabIndex = -1;
  close.title = 'Close (Ctrl+Shift+W)';
  element.append(close);
  return element;
}

/** The tab's name in its two parts: where, which gives way first when it's tight, and what runs there. */
function paintTitle(node, tab) {
  const place = tab.name ? '' : `${tab.target.name}: `;
  setText(node.querySelector('.tab-place'), place);
  setText(node.querySelector('.tab-what'), tabTitle(tab).slice(place.length));
}

/**
 * The window's name, "api: ✳ Fix the login test — D:\code\api" (a renamed tab adds what its program says), and in
 * the title bar only where that is: the tab says the rest, and a title that changes all the time is no place to look.
 */
function renderContextTitle() {
  const current = activeTab();
  if (!current) {
    setContextTitle('', '');
    return;
  }
  const parts = [tabTitle(current), hiddenProgramTitle(current), current.target.dir];
  const { name, dir } = current.target;
  setContextTitle(parts.filter(Boolean).join(' — '), `${name} — ${dir}`);
}

function renderTabs() {
  // A tab being renamed keeps its text box (and the typing in it) across the rebuild.
  const renaming = state.renaming?.kind === 'tab' ? state.renaming : null;
  const hadFocus = renaming && document.activeElement === renaming.input;
  const selection = renaming ? [renaming.input.selectionStart, renaming.input.selectionEnd] : null;
  if (renaming) renaming.moving = true;
  dom.tabs.replaceChildren(...state.tabs.map((tab, index) => tabElement(tab, index === state.active)));
  if (renaming) {
    renaming.moving = false;
    if (hadFocus && renaming.input.isConnected) {
      renaming.input.focus({ preventScroll: true });
      renaming.input.setSelectionRange(selection[0], selection[1]);
    }
  }
  for (const tab of state.tabs) {
    if (tab.target.hex) tab.view.style.setProperty('--ws-color', tab.target.hex);
    else tab.view.style.removeProperty('--ws-color');
  }
  paintHost();
  sidebar.placeTabs();
  updateBadges();
  renderContextTitle();
  showActiveTab();
  lastTabs.changed(); // whatever is remembered of a tab, changing it ends up here
}

/** Bring the active tab into view among the others. */
function showActiveTab() {
  const active = activeTab();
  const element = active ? tabElementFor(active) : null;
  if (element) element.scrollIntoView({ block: 'nearest', inline: 'nearest' });
}

function paneActivity(pane, time) {
  const session = pane.session;
  if (!session) return 'seen';
  return (
    quietly(() => {
      if (!session.running && session.exitCode !== null && session.exitCode !== undefined) return 'exited';
      return session.activity(time);
    }) ?? 'seen'
  );
}

/** The tab's badge: any pane waiting, else any busy, else 'exited' once every session ended. */
function tabActivity(tab, time) {
  const kinds = tab.panes.filter((pane) => pane.session).map((pane) => paneActivity(pane, time));
  if (!kinds.length) return 'seen';
  if (kinds.includes('waiting')) return 'waiting';
  if (kinds.includes('busy')) return 'busy';
  if (kinds.every((kind) => kind === 'exited')) return 'exited';
  return 'seen';
}

function waitingTabs(time) {
  return state.tabs.filter((tab) => tabActivity(tab, time) === 'waiting');
}

function paintBadgeSpan(span, kind, title) {
  const badge = BADGES[kind] ?? BADGES.seen;
  const base = span.classList.contains('pane-badge') ? 'pane-badge' : 'tab-badge';
  const className = badge.className ? `${base} ${badge.className}` : base;
  if (span.className !== className) span.className = className;
  if (span.textContent !== badge.text) span.textContent = badge.text;
  setTip(span, title ?? badge.title);
}

function paintBadge(element, tab, time) {
  const kind = tabActivity(tab, time);
  element.classList.toggle('exited', kind === 'exited');
  const span = element.querySelector('.tab-badge');
  if (!span) return;
  let title = null;
  if (kind === 'exited') {
    title = tab.panes.length === 1 ? `Exited with code ${tab.panes[0].session?.exitCode}` : 'Every pane has exited';
  } else if (kind === 'waiting' && tab.panes.length > 1) {
    const which = tab.panes
      .map((pane, i) => (paneActivity(pane, time) === 'waiting' ? String(i + 1) : null))
      .filter(Boolean);
    title = `Waiting for you in pane ${which.join(', ')}`;
  }
  paintBadgeSpan(span, kind, title);
}

function paintPaneBadge(pane, time) {
  const span = pane.header.querySelector('.pane-badge');
  if (!span) return;
  const kind = paneActivity(pane, time);
  paintBadgeSpan(span, kind, kind === 'exited' ? `Exited with code ${pane.session?.exitCode}` : null);
  pane.box.classList.toggle('waiting', kind === 'waiting');
}

/** What `tab`, the one in front, shows at `time` counts as seen, and what comes `until` then. */
function markLookedAt(tab, time, until) {
  const justShown = time - tab.shownAt < SHOWN_SEEN_MS;
  tab.panes.forEach((pane, i) => {
    if (pane.session && (i === tab.focus || justShown)) quietly(() => pane.session.markSeen(until));
  });
}

/**
 * Updates badges in place (never rebuilds the tab bar, so clicks aren't lost).
 * The focused pane of the active tab counts as seen, and right after the tab
 * was shown (or opened) all its panes do. Later, another pane that went quiet
 * after new output shows the waiting dot.
 */
function updateBadges() {
  const time = clock();
  const active = activeTab();
  if (active && document.hasFocus()) markLookedAt(active, time, time);
  // What reopened tabs print first is no news, also behind the tab in front.
  for (const tab of state.tabs) {
    if (time - tab.reopenedAt >= SHOWN_SEEN_MS) continue;
    for (const pane of tab.panes) quietly(() => pane.session?.markSeen(time));
  }
  for (const element of dom.tabs.children) {
    const tab = tabFor(element);
    if (tab) paintBadge(element, tab, time);
  }
  if (active && active.panes.length > 1) {
    for (const pane of active.panes) paintPaneBadge(pane, time);
  }
  sidebar.paintBadges(time);
  statusBar.countSessions(state.tabs.map((tab) => tabActivity(tab, time)));
  const panes = state.tabs.flatMap((tab) => tab.panes).filter((pane) => pane.session);
  attention.update({
    tabs: waitingTabs(time).length,
    sessions: new Map(panes.map((pane) => [pane.session, paneActivity(pane, time)])),
    away: !document.hasFocus(),
  });
}

function renderWelcome() {
  dom.welcome.hidden = state.tabs.length > 0;
  const none = state.overview !== null && state.overview.workspaces.length === 0;
  setText(dom.welcomeText, none ? NO_WORKSPACES_TEXT : WELCOME_TEXT);
  if (state.overview) drawStartScreen(state.overview.workspaces);
}

/** With no tabs, focus goes to the workspace list (or the "+" button when the sidebar is hidden). */
function focusHome() {
  if (!state.sidebarHidden) sidebar.focus();
  else dom.newTab.focus({ preventScroll: true });
}

/** The keyboard goes to the tab on show. */
function focusTerminal() {
  const tab = activeTab();
  if (tab) focusPane(tab, tab.focus);
  else focusHome();
}

function activateTab(index) {
  const next = state.tabs[index];
  if (!next) return;
  const previous = activeTab();
  state.active = index;
  if (previous && previous !== next) previous.view.hidden = true;
  next.view.hidden = false;
  next.shownAt = clock();
  next.lastUsed = ++state.uses;
  sidebar.tabShown(next);
  // show() focuses each terminal, which would make the last pane the focused one.
  const focus = next.focus;
  for (const pane of next.panes) {
    if (pane.session) safely('Showing a pane', () => pane.session.show());
  }
  next.focus = focus;
  focusPane(next, focus);
  renderTabs();
  renderWelcome();
  refreshGit();
}

function cycleTabs(delta) {
  const count = state.tabs.length;
  if (!count) return;
  const from = state.active < 0 ? 0 : state.active;
  activateTab((from + delta + count) % count);
}

/** Ctrl+Shift+A: to the next waiting tab, and to the pane in it. */
function goToWaiting() {
  updateBadges(); // what the user is looking at has been seen by now
  const time = clock();
  const next = nextWaiting(state.tabs.map((tab) => tab.panes.map((pane) => paneActivity(pane, time))), state.active);
  if (!next) {
    showMessage('No session is waiting for you.');
    return;
  }
  const tab = state.tabs[next.tab];
  tab.focus = next.pane;
  if (tab === activeTab()) focusTerminal();
  else activateTab(next.tab);
}

/** Opens a one-pane tab running `launch`. */
async function openTab(target, launch) {
  await openLayoutTab(target, 'single', [launch]);
}

/** A workspace's saved layout, every pane starting what was saved for it. */
async function openSavedLayout(name) {
  const ws = findWorkspace(name);
  if (!ws) throw new Error(`The workspace ${name} is gone.`);
  const { info, panes } = savedLayout(ws);
  await openLayoutTab(workspaceTarget(ws), info.id, panes);
}

/** Double-click / "open": the saved layout if there is one, else a shell. */
async function openWorkspace(name) {
  const ws = findWorkspace(name);
  if (!ws) return;
  if (ws.hasLayout) await openSavedLayout(name);
  else await openTab(workspaceTarget(ws), SHELL);
}

/**
 * A new tab in front, its panes still without content. Its `opening` ends when they have some.
 * `place`: for a closed tab that comes back, where it was (`placeOf`); otherwise it goes to the end.
 */
function addTab(target, layoutId, place = null) {
  const info = layoutInfo(layoutId);
  const tab = {
    tabId: place?.id ?? state.nextTabId++,
    target: { ...target },
    // The name the user gave the tab ('' = automatic: workspace and what the program says).
    name: '',
    layout: info.id,
    split: { x: SPLIT.even, y: SPLIT.even },
    panes: [],
    dividers: [],
    focus: 0,
    view: null,
    closed: false,
    opening: true,
    shownAt: 0,
    reopenedAt: 0,
    lastUsed: 0,
    fitTimer: 0,
  };
  tab.view = createTabView(tab);
  for (let i = 0; i < info.panes; i++) tab.panes.push(createPane(tab));
  buildLayout(tab);
  const index = place ? indexIn(place) : state.tabs.length;
  state.tabs.splice(index, 0, tab);
  if (index <= state.active) state.active += 1; // the tab in front until now moved along
  activateTab(index);
  return tab;
}

/** Where a tab is in the tab bar: { id, left: the ids of the tabs left of it, the nearest first }. */
function placeOf(tab) {
  const left = state.tabs.slice(0, state.tabs.indexOf(tab)).map((one) => one.tabId);
  return { id: tab.tabId, left: left.reverse() };
}

/** The index for a tab that was in `place`: right of the nearest one on its left that is still open. */
function indexIn({ left }) {
  const neighbor = left.map((id) => state.tabs.findIndex((tab) => tab.tabId === id)).find((index) => index >= 0);
  return (neighbor ?? -1) + 1;
}

/** Opens a tab with `layoutId`, starting launches[i] in pane i (a shell where none is given). */
async function openLayoutTab(target, layoutId, launches) {
  if (folderMissing(target)) return;
  const previous = activeTab();
  const tab = addTab(target, layoutId);

  const wanted = tab.panes.map((_, i) => (isLaunch(launches[i]) ? launches[i] : SHELL));
  const results = await Promise.allSettled(tab.panes.map((pane, i) => startPane(pane, wanted[i])));
  tab.opening = false;
  if (tab.closed) return;
  if (activeTab() === tab) tab.shownAt = clock(); // their first screens count as seen
  const failures = results.filter((result) => result.status === 'rejected');

  if (tab.panes.length === 1 && failures.length === 1) {
    // A one-pane tab that couldn't start: back to where the user was, and say why.
    const wasActive = activeTab() === tab;
    removeTab(tab);
    if (wasActive && previous && state.tabs.includes(previous)) activateTab(state.tabs.indexOf(previous));
    showMessage(
      `Couldn't start ${target.name}: ${launchLabel(wanted[0])}: ${errorText(failures[0].reason)}`,
      'bad',
    );
    return;
  }
  if (failures.length) {
    showMessage(
      `${plural(failures.length, 'pane')} of ${target.name} couldn't start. The pane${failures.length === 1 ? ' says' : 's say'} why.`,
      'warn',
    );
  }
  if (activeTab() === tab && !isDialogOpen()) focusPane(tab, tab.focus);
  // The backend marked the workspace as used: refresh the recent-first order.
  if (target.workspace) run(refreshOverview);
}

/**
 * A tab as it's remembered (RememberedTab in src/tabs.rs): what the user set up, and never what a program
 * says it's doing, because that can quote a conversation.
 */
function rememberedTab(tab) {
  return {
    dir: tab.target.dir,
    workspace: tab.target.workspace,
    name: tab.name,
    layout: tab.layout,
    panes: tab.panes.map((pane) => ({ launch: savedLaunch(pane.launch ?? pane.before), name: pane.name })),
    front: tab === activeTab(),
  };
}

/**
 * Brings back remembered tabs, as api.returningTabs answered: shells start, the other panes wait for a
 * choice, and the tab that was in front is in front again. Resolves to how many panes couldn't start.
 * `place`: where a closed tab was, when it is the only one.
 *
 * All of them are set up before the first `await`. A terminal has to be showing while it's made, so each tab
 * shows for that moment, but nobody sees them flash by, and no key can land in the wrong one.
 */
async function reopenTabs(returning, mayFocus, place = null) {
  if (!returning.length) return 0;
  const elsewhere = mayFocus() ? null : document.activeElement;
  const starting = [];
  const tabs = returning.map((saved) => {
    const ws = saved.workspace ? findWorkspace(saved.workspace) : null;
    const tab = addTab(ws ? workspaceTarget(ws) : folderTarget(saved.dir), saved.layout, place);
    tab.name = cleanName(saved.name);
    saved.panes.forEach(({ name, start, first, gone, resume }, i) => {
      const pane = tab.panes[i];
      if (!pane) return;
      pane.name = cleanName(name);
      if (start) {
        starting.push(startPane(pane, start));
        return;
      }
      pane.before = first;
      pane.resumeFrom = resume;
      if (gone) pane.error = `A CLI ran here with the profile ${gone}, which is gone.`;
      showPicker(pane);
    });
    tab.reopenedAt = clock();
    return tab;
  });
  const front = tabs[Math.max(0, returning.findIndex((saved) => saved.front))];
  activateTab(state.tabs.indexOf(front));
  elsewhere?.focus({ preventScroll: true });

  const results = await Promise.allSettled(starting);
  for (const tab of tabs) {
    tab.opening = false;
    tab.reopenedAt = clock();
  }
  if (activeTab() === front && !isDialogOpen() && mayFocus()) focusPane(front, front.focus);
  run(refreshOverview); // the backend marked their workspaces as used
  return results.filter((result) => result.status === 'rejected').length;
}

/** Removes a tab right away (ends its sessions). */
function removeTab(tab) {
  const index = state.tabs.indexOf(tab);
  if (index < 0) return;
  tab.closed = true;
  cancelRenameIn(tab);
  clearTimeout(tab.fitTimer);
  for (const pane of tab.panes) dropPaneContent(pane);
  tab.view.remove();
  state.tabs.splice(index, 1);
  sidebar.tabClosed(tab);
  jump.refresh();

  if (index < state.active) {
    state.active -= 1;
  } else if (index === state.active) {
    state.active = -1;
    if (state.tabs.length) {
      activateTab(Math.min(index, state.tabs.length - 1));
      return;
    }
  }
  renderTabs();
  renderWelcome();
  refreshGit();
  if (!state.tabs.length) focusHome();
}

/** Closes a tab, asking first when any of its programs is still running. */
async function closeTab(tab, { ask = true } = {}) {
  if (!state.tabs.includes(tab)) return;
  const running = tab.panes.filter(paneRunning).length;
  if (ask && running) {
    const message =
      tab.panes.length === 1
        ? `End ${tabTitle(tab)}? It's still running.`
        : `Close ${tab.target.name} with all its panes? ${running === 1 ? 'A session is' : `${running} sessions are`} still running.`;
    const ok = await confirmDialog({ title: 'End session', message, confirmLabel: 'End', danger: true });
    if (!ok || !state.tabs.includes(tab)) return;
  }
  lastTabs.closing(rememberedTab(tab), placeOf(tab));
  removeTab(tab);
}

async function closeActiveTab() {
  const tab = activeTab();
  if (tab) await closeTab(tab);
}

function onPaneExit(pane, code) {
  updateBadges();
  const tab = pane.tab;
  const exitCode = code ?? quietly(() => pane.session?.exitCode);
  const seen = tab === activeTab() && tab.panes[tab.focus] === pane && document.hasFocus();
  if (!seen) {
    showMessage(
      `${tab.name || tab.target.name}: ${pane.name || launchLabel(pane.launch)} exited with code ${exitCode}.`,
      exitCode === 0 ? 'info' : 'warn',
    );
  }
}

/**
 * The program changed its title (Claude Code does as it works, cmd while a
 * command runs): update the pane header, the tab and the window title in place.
 */
function onPaneTitle(pane, title) {
  pane.programTitle = typeof title === 'string' ? title : '';
  if (!state.tabs.includes(pane.tab)) return;
  paintPaneHeader(pane);
  paintTabTitle(pane.tab);
}

/** Updates the tab's text, tooltip and (when active) the window title, in place. */
function paintTabTitle(tab) {
  const element = tabElementFor(tab);
  if (element) {
    const title = element.querySelector('.tab-title');
    if (title) paintTitle(title, tab);
    // Updates a showing tooltip in place (a native one would blink with every change).
    setTip(element, tabTooltip(tab));
  }
  sidebar.paintTab(tab);
  if (tab === activeTab()) renderContextTitle();
}

// ---------------------------------------------------------------------------
// Renaming tabs and panes, in place: double-click, the right-click menu, or
// Ctrl+Shift+R (the active tab). Enter or clicking away keeps the name, Esc
// cancels, and an empty name goes back to the automatic one.

const NAME_MAX = 80;

/** A name as typed: no control characters, single spaces, at most NAME_MAX characters. */
function cleanName(text) {
  return [...String(text ?? '').replace(/[\u0000-\u001f\u007f-\u009f]/g, ' ').replace(/\s+/g, ' ').trim()]
    .slice(0, NAME_MAX)
    .join('');
}

function renameInput(value, label) {
  const input = el('input', 'rename-input');
  input.type = 'text';
  input.value = value;
  input.maxLength = NAME_MAX * 2; // characters, not code points; cleanName has the last word
  input.spellcheck = false;
  input.autocomplete = 'off';
  input.placeholder = 'Automatic name';
  input.setAttribute('aria-label', label);
  input.title = 'Enter to keep · Esc to cancel · empty for the automatic name';
  return input;
}

/** Starts renaming `target` (a tab, or a pane when kind is 'pane'). */
function startRename(kind, target) {
  finishRename(true);
  const tab = kind === 'tab' ? target : target.tab;
  if (!state.tabs.includes(tab) || (kind === 'pane' && !tab.panes.includes(target))) return;
  const initial = target.name || (kind === 'tab' ? tabTitle(tab) : paneLabel(target));
  const input = renameInput(initial, kind === 'tab' ? 'Tab name' : 'Pane name');
  const renaming = { kind, target, input, initial, moving: false };
  state.renaming = renaming;

  input.addEventListener('keydown', (event) => {
    if (event.isComposing) return;
    if (event.key === 'Enter' || event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      finishRename(event.key === 'Enter');
    }
  });
  input.addEventListener('blur', () => {
    // Moving the box during a tab bar rebuild isn't leaving it.
    if (state.renaming === renaming && !renaming.moving) finishRename(true);
  });
  // The tab bar and pane headers keep focus in the terminal on mousedown; not in here.
  for (const type of ['mousedown', 'click', 'dblclick', 'auxclick', 'contextmenu']) {
    input.addEventListener(type, (event) => event.stopPropagation());
  }

  if (kind === 'tab') {
    renderTabs();
  } else {
    target.header.classList.add('renaming');
    target.header.querySelector('.pane-badge').before(input);
  }
  input.focus({ preventScroll: true });
  input.select();
}

/** Ends renaming: keeps what was typed when `save`, otherwise the old name. */
function finishRename(save) {
  const renaming = state.renaming;
  if (!renaming) return;
  state.renaming = null;
  const { kind, target, input, initial } = renaming;
  const tab = kind === 'tab' ? target : target.tab;
  const wasFocused = document.activeElement === input;
  input.remove();
  if (kind === 'pane') target.header.classList.remove('renaming');
  if (save && input.value !== initial) target.name = cleanName(input.value);
  if (!state.tabs.includes(tab)) return;
  if (kind === 'pane') paintPaneHeader(target);
  renderTabs();
  // Back to typing in the program, unless the user went somewhere else.
  if (wasFocused && activeTab() === tab && !isDialogOpen()) focusPane(tab, tab.focus);
}

/** Drops a rename that belongs to a tab (or pane) that's going away. */
function cancelRenameIn(tab, pane = null) {
  const renaming = state.renaming;
  if (!renaming) return;
  const owner = renaming.kind === 'tab' ? renaming.target : renaming.target.tab;
  if (owner !== tab || (pane && renaming.target !== pane)) return;
  state.renaming = null;
  renaming.input.remove();
  if (renaming.kind === 'pane') renaming.target.header.classList.remove('renaming');
}

function renameActiveTab() {
  const tab = activeTab();
  if (tab) startRename('tab', tab);
}

function clearName(kind, target) {
  target.name = '';
  if (kind === 'pane') paintPaneHeader(target);
  renderTabs();
}

function onTabsMouseDown(event) {
  // Clicking a tab keeps focus in the terminal; middle-click doesn't autoscroll.
  if (event.target.closest('.tab')) event.preventDefault();
}



function onTabsClick(event) {
  const element = event.target.closest('.tab');
  if (!element) return;
  const tab = tabFor(element);
  if (!tab) return;
  if (event.target.closest('.tab-close')) {
    run(() => closeTab(tab));
    return;
  }
  activateTab(state.tabs.indexOf(tab));
  // A double-click renames. Each click rebuilds the tab bar, so no `dblclick`
  // event comes (its two clicks land on different nodes): count clicks instead.
  if (event.detail === 2) startRename('tab', tab);
}

function onTabsContextMenu(event) {
  const element = event.target.closest('.tab');
  const tab = element ? tabFor(element) : null;
  event.preventDefault();
  if (tab) run(() => tabMenu(tab, { x: event.clientX, y: event.clientY }));
}

/**
 * Right-click on a tab, or on its row in the sidebar: rename it, save its folder as a workspace (when it isn't one),
 * or close it.
 */
async function tabMenu(tab, anchor) {
  const items = [menuItem({ label: 'Rename tab…', value: 'rename', keys: action('rename-tab').keys })];
  if (tab.name) items.push(menuItem({ label: 'Use the automatic name', value: 'auto' }));
  if (!tab.target.workspace) {
    items.push(menuItem({ label: 'Save folder as workspace…', value: 'save', separatorBefore: true }));
  }
  items.push(menuItem({ label: 'Close tab', value: 'close', keys: action('close-tab').keys, separatorBefore: true }));
  items.push(menuItem({ label: 'Reopen closed tab', value: 'reopen', keys: action('reopen-tab').keys }));
  const choice = await showMenu({ anchor, title: tabTitle(tab), subtitle: tab.target.dir, items });
  if (!state.tabs.includes(tab)) return;
  if (choice === 'rename') {
    // Its name is changed in the tab bar, so that's where to look.
    if (tab !== activeTab()) activateTab(state.tabs.indexOf(tab));
    startRename('tab', tab);
  } else if (choice === 'auto') clearName('tab', tab);
  else if (choice === 'save') await sidebar.saveFolderAsWorkspace(tab.target.dir);
  else if (choice === 'close') await closeTab(tab);
  else if (choice === 'reopen') await lastTabs.reopenClosed();
}

function onTabsAuxClick(event) {
  if (event.button !== 1) return;
  const element = event.target.closest('.tab');
  const tab = element ? tabFor(element) : null;
  if (!tab) return;
  event.preventDefault();
  run(() => closeTab(tab));
}

// ---------------------------------------------------------------------------
// Session exits (backend event)

function onSessionExit(payload) {
  const { id, code } = payload ?? {};
  const pane = paneBySession(id);
  if (pane) {
    safely('Session exit', () => pane.session.handleExit(code));
    return;
  }
  // The exit can arrive before start() has resolved with the id: keep it for a moment.
  state.pendingExits.set(String(id), { code, at: clock() });
}

function deliverPendingExits() {
  if (!state.pendingExits.size) return;
  const time = clock();
  for (const [id, { code, at }] of state.pendingExits) {
    const pane = paneBySession(id);
    if (pane) {
      state.pendingExits.delete(id);
      safely('Session exit', () => pane.session.handleExit(code));
    } else if (time - at > PENDING_EXIT_MS) {
      state.pendingExits.delete(id);
    }
  }
}

// ---------------------------------------------------------------------------
// The directory that the status bar and the panel on the right are about

/** The folder whose git status the corner shows: the active tab's, else the selected workspace's. */
function gitDir() {
  const tab = activeTab();
  if (tab) return tab.target.dir;
  const ws = findWorkspace(sidebar.selectedWorkspace());
  return ws ? ws.dir : null;
}

/** Ask for its git status. */
function refreshGit() {
  review.setDir(gitDir());
  statusBar.refreshGit();
}

// ---------------------------------------------------------------------------
// Text size, sidebar, layout

function setFontSize(px) {
  const size = clampFontSize(px);
  if (size !== state.fontSize) {
    state.fontSize = size;
    writeStorage(STORAGE.fontSize, String(size));
    for (const tab of state.tabs) {
      for (const pane of tab.panes) {
        if (pane.session) safely('Text size', () => pane.session.setFontSize(size));
      }
    }
    review.setFontSize(size);
    fitActive();
  }
  showMessage(`Text size ${size}px`, 'info', 2000);
}

const changeFontSize = (delta) => setFontSize(state.fontSize + delta);
const resetFontSize = () => setFontSize(FONT_SIZE.initial);

function applySidebar() {
  document.body.classList.toggle('sidebar-hidden', state.sidebarHidden);
}

function toggleSidebar() {
  const hadFocus = dom.sidebar.contains(document.activeElement);
  state.sidebarHidden = !state.sidebarHidden;
  writeStorage(STORAGE.sidebarHidden, String(state.sidebarHidden));
  applySidebar();
  requestAnimationFrame(fitActive);

  const tab = activeTab();
  if (state.sidebarHidden && hadFocus) {
    if (tab) focusPane(tab, tab.focus);
    else focusHome();
  } else if (!state.sidebarHidden && !tab) {
    sidebar.focus();
  }
}

function fitTab(tab) {
  if (!tab) return;
  clearTimeout(tab.fitTimer);
  tab.fitTimer = 0;
  // Programs redraw after a resize: that output isn't news, so count it as seen.
  if (tab === activeTab()) tab.shownAt = clock();
  for (const pane of tab.panes) {
    if (pane.session) quietly(() => pane.session.fit());
  }
}

/** While a divider is dragged: refit at most every FIT_DELAY_MS * 2. */
function fitTabSoon(tab) {
  if (tab.fitTimer) return;
  tab.fitTimer = setTimeout(() => {
    tab.fitTimer = 0;
    fitTab(tab);
  }, FIT_DELAY_MS * 2);
}

function fitActive() {
  fitTab(activeTab());
}

function fitActiveSoon() {
  clearTimeout(state.fitTimer);
  state.fitTimer = setTimeout(fitActive, FIT_DELAY_MS);
}

// ---------------------------------------------------------------------------
// Keyboard shortcuts (window, capture phase: they work while a terminal has focus)

/** The letter of a key: by character on Latin layouts, by physical key on others. */
function letterOf(event) {
  if (/^[a-z]$/i.test(event.key)) return event.key.toUpperCase();
  const match = /^Key([A-Z])$/.exec(event.code);
  return match ? match[1] : null;
}

/** What each action of actions.js does. `target`: where the keyboard was, when a key asked for it. */
const RUN = {
  'new-session': () => newSessionMenu(dom.newTab),
  resume: async () => resumeSaved(hereTarget(await ensureOverview())),
  'next-waiting': goToWaiting,
  layout: () => layoutMenu(dom.tabLayout),
  'rename-tab': renameActiveTab,
  'close-tab': closeActiveTab,
  'reopen-tab': () => lastTabs.reopenClosed(),
  jump: () => jump.open(),
  find: (target) => find(target),
  'new-workspace': () => sidebar.newWorkspace(),
  'open-folder': () => openFolder(),
  'new-folder': () => sidebar.newFolder(),
  files: () => review.toggle('files', { focus: true }),
  review: () => review.toggle('review', { focus: true }),
  sidebar: toggleSidebar,
  theme: () => {
    setTheme(theme() === 'light' ? 'dark' : 'light', { remember: true });
    showMessage(`${theme() === 'light' ? 'Light' : 'Dark'} theme. In Settings (Ctrl+,) it can also follow Windows.`);
  },
  bigger: () => changeFontSize(1),
  smaller: () => changeFontSize(-1),
  'normal-size': resetFontSize,
  settings: openSettings,
  'config-sync': async () => {
    if (await configSyncDialog({ api })) await editSharedFiles();
  },
  shortcuts: async () => {
    await shortcutsDialog();
    if (document.activeElement === document.body) focusTerminal();
  },
};

/** Without a key, the terminal in front counts as where the keyboard was. */
function runAction(id, target = activeTab()?.panes[activeTab().focus]?.content ?? null) {
  return RUN[id](target);
}

/** { run, once } for a shortcut we handle, else null. `once`: ignore auto-repeat. */
function shortcutFor(event) {
  if (!event.ctrlKey || event.altKey || event.metaKey) return null;
  const { key, code, shiftKey: shift } = event;

  if (key === 'Tab') return { run: () => cycleTabs(shift ? -1 : 1) };
  if (!shift) {
    if (key === ',' || code === 'Comma') return { once: true, run: RUN.settings };
    // Ctrl+F searches the sidebar too, except where it belongs to someone else: a terminal's
    // program, or another text field.
    if (letterOf(event) === 'F' && !inTerminal(event.target) && !inFiles(event.target) && !isOtherTextField(event.target)) {
      return { once: true, run: () => sidebar.focusSearch() };
    }
    const digit = /^Digit([1-9])$/.exec(code);
    if (digit) return { run: () => activateTab(Number(digit[1]) - 1) };
    if (code === 'Digit0' || code === 'Numpad0') return { run: RUN['normal-size'] };
    if (key === 'PageDown') return { run: () => cycleTabs(1) };
    if (key === 'PageUp') return { run: () => cycleTabs(-1) };
  }
  // "/" itself on a keyboard where it takes Shift, such as a German one.
  if (shift && (key === '?' || key === '/' || code === 'Slash')) return { once: true, run: RUN.shortcuts };
  if (key === '+' || key === '=' || code === 'NumpadAdd') return { run: RUN.bigger };
  // Ctrl+Shift+- is Ctrl+_ (undo in many CLIs): leave it to the terminal.
  if (code === 'NumpadSubtract' || (key === '-' && !shift)) return { run: RUN.smaller };
  const asked = shift ? actionFor(`Ctrl+Shift+${letterOf(event)}`) : null;
  if (!asked || (asked.id === 'reopen-tab' && canRedo(event.target))) return null;
  return { once: true, run: () => runAction(asked.id, event.target) };
}

const ARROWS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };

/** Alt+Arrow moves between the panes of a split tab (as in Windows Terminal); otherwise it goes to the program. */
function paneMoveFor(event) {
  if (!event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || inFiles(event.target)) return null;
  const direction = ARROWS[event.key];
  const tab = activeTab();
  if (!direction || !tab || tab.panes.length < 2) return null;
  return {
    run: () => {
      const index = paneInDirection(tab, direction);
      if (index >= 0) focusPane(tab, index);
    },
  };
}

function isReloadKey(event) {
  if (event.key === 'F5') return true;
  return event.ctrlKey && !event.altKey && !event.metaKey && letterOf(event) === 'R';
}

function inTerminal(target) {
  return target instanceof Element && target.closest('.terminal-pane') !== null && !target.closest('.find-bar');
}

/** The Files view has its own find, and its editor uses Alt+Arrow. */
function inFiles(target) {
  return target instanceof Element && target.closest('.files-view') !== null;
}

function isOtherTextField(target) {
  return (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) && !sidebar.isSearchBox(target);
}

/** Where Ctrl+Shift+Z is redo: a text field, or a document. */
function canRedo(target) {
  if (inTerminal(target)) return false; // xterm.js reads the keys in a text field
  return sidebar.isSearchBox(target) || isOtherTextField(target) || (target instanceof Element && target.closest('.doc-body') !== null);
}

function onShortcut(event) {
  if (event.isComposing || isDialogOpen()) return;
  const shortcut = shortcutFor(event) ?? paneMoveFor(event);
  if (shortcut) {
    event.preventDefault();
    event.stopPropagation();
    if (!(shortcut.once && event.repeat)) run(shortcut.run);
    return;
  }
  // No page reloads (they would end every session), except inside a terminal,
  // where these keys belong to the program (Ctrl+R: reverse search, ...).
  if (isReloadKey(event) && !inTerminal(event.target)) event.preventDefault();
}

// ---------------------------------------------------------------------------
// Window-level events

/** The browser's context menu only in text fields (not in terminals). */
function onContextMenu(event) {
  const target = event.target;
  let allowed = false;
  if (target instanceof Element && !inTerminal(target)) {
    if (target instanceof HTMLTextAreaElement) allowed = true;
    else if (target instanceof HTMLInputElement) allowed = TEXT_INPUT_TYPES.has(target.type);
    else allowed = target instanceof HTMLElement && target.isContentEditable;
  }
  if (!allowed) event.preventDefault();
}

function onWindowFocus() {
  run(refreshOverview);
  refreshGit();
  review.refresh();
  updateBadges();
}

/** The user goes to another program (or into a frame of ours, which is no leaving). */
function onWindowBlur() {
  const tab = activeTab();
  if (!tab || document.hasFocus()) return;
  const time = clock();
  markLookedAt(tab, time, time + LEFT_SEEN_MS);
  updateBadges();
}

async function onConfirmQuit(running) {
  if (state.quitAsking) return;
  state.quitAsking = true;
  const quit = async () => {
    await lastTabs.quitting();
    await api.quit();
  };
  try {
    const count = Number(running) || 0;
    const unsaved = await review.flush();
    if (!count && !unsaved) {
      await quit();
      return;
    }
    const why = [];
    if (count) {
      why.push(
        count === 1
          ? 'A session is still running. Quitting ends it.'
          : `${count} sessions are still running. Quitting ends them all.`,
      );
    }
    if (unsaved) {
      why.push(
        unsaved === 1
          ? "Your edits in one document couldn't be saved. Quitting throws them away."
          : `Your edits in ${unsaved} documents couldn't be saved. Quitting throws them away.`,
      );
    }
    const ok = await confirmDialog({
      title: 'Quit CLI Workspaces',
      message: why.join('\n\n'),
      confirmLabel: 'Quit',
      danger: true,
    });
    if (ok) await quit();
  } catch (err) {
    showMessage(`Couldn't quit: ${errorText(err)}`, 'bad');
  } finally {
    state.quitAsking = false;
  }
}

function wireEvents() {
  window.addEventListener('keydown', onShortcut, true);
  document.addEventListener('contextmenu', onContextMenu);
  window.addEventListener('focus', onWindowFocus);
  window.addEventListener('blur', onWindowBlur);
  window.addEventListener('unhandledrejection', (event) => showMessage(errorText(event.reason), 'bad'));

  sidebar.listen();
  dom.commandCenter.addEventListener('mousedown', (event) => event.preventDefault()); // Esc goes back to where it was
  dom.commandCenter.addEventListener('click', () => run(() => jump.open()));
  dom.showShortcuts.addEventListener('mousedown', (event) => event.preventDefault());
  dom.showShortcuts.addEventListener('click', () => run(RUN.shortcuts));
  dom.openSettings.addEventListener('click', () => run(openSettings));
  dom.toggleReview.addEventListener('mousedown', (event) => event.preventDefault());
  dom.toggleReview.addEventListener('click', () => review.toggle('review'));
  dom.toggleFiles.addEventListener('mousedown', (event) => event.preventDefault());
  dom.toggleFiles.addEventListener('click', () => review.toggle('files'));
  dom.newTab.addEventListener('click', () => run(() => newSessionMenu(dom.newTab)));
  dom.tabLayout.addEventListener('mousedown', (event) => event.preventDefault());
  dom.tabLayout.addEventListener('click', () => run(() => layoutMenu(dom.tabLayout)));

  dom.tabs.addEventListener('mousedown', onTabsMouseDown);
  dom.tabs.addEventListener('click', onTabsClick);
  dom.tabs.addEventListener('auxclick', onTabsAuxClick);
  dom.tabs.addEventListener('contextmenu', onTabsContextMenu);

  new ResizeObserver(fitActiveSoon).observe(dom.terminalHost);
  new ResizeObserver(showActiveTab).observe(dom.tabs); // a panel that opens leaves less room for them

  api.onSessionExit(onSessionExit).catch((err) => showMessage(`Couldn't watch sessions: ${errorText(err)}`, 'bad'));
  api.onConfirmQuit((running) => run(() => onConfirmQuit(running))).catch((err) =>
    showMessage(`Couldn't watch for quit: ${errorText(err)}`, 'bad'),
  );
}

function startTimers() {
  setInterval(() => {
    deliverPendingExits();
    updateBadges();
  }, BADGE_MS);
  setInterval(() => {
    if (document.hidden) return;
    refreshGit();
    review.refresh();
  }, GIT_POLL_MS);
  setInterval(() => {
    if (!document.hidden) run(refreshOverview);
  }, OVERVIEW_MS);
}

// ---------------------------------------------------------------------------
// Start

async function start() {
  initTooltips();
  const layoutIcon = icon('layout', 'tab-layout-icon');
  if (layoutIcon) dom.tabLayout.append(layoutIcon);
  for (const [button, name] of [
    [dom.openSettings, 'settings'],
    [dom.newTab, 'plus'],
    [dom.commandCenter, 'search'],
    [dom.showShortcuts, 'keyboard'],
    [dom.toggleFiles, 'files'],
    [dom.toggleReview, 'review'],
  ]) {
    const svg = button ? icon(name, 'button-svg') : null;
    if (svg) button.prepend(svg);
  }
  dom.commandCenter.append(keyCaps(action('jump').keys));
  initSidebarWidth({ sidebar: dom.sidebar, resized: fitActiveSoon });
  onTheme(followTheme);
  followTheme();
  applySidebar();
  renderWelcome();

  // Sessions from before a page reload can't be reached anymore: end them.
  try {
    await api.resetSessions();
  } catch (err) {
    showMessage(`Couldn't end old sessions: ${errorText(err)}`, 'bad');
  }
  initTitlebar({ onToggleSidebar: toggleSidebar });
  api.about().then(renderVersion, (err) => console.warn('version', err));
  await refreshOverview();
  sidebar.selectFirst(); // so its git status shows right away
  await lastTabs.load();
  wireEvents();
  startTimers();
  refreshGit();
  review.restore();
  focusHome();
  exposeDiagnostics();
}

/** The app's version on the start screen, and with its commit in the tooltip of the name in the title bar. */
function renderVersion({ version, commit }) {
  const base = commit.replace(/-dirty$/, '');
  const built = !commit
    ? ''
    : commit === base
      ? `\nBuilt from commit ${base}`
      : `\nBuilt from commit ${base} plus uncommitted changes`;
  byId('welcome-version').textContent = `Version ${version}.`;
  for (const id of ['app-name', 'welcome-version']) byId(id).title = `CLI Workspaces ${version}${built}`;
}

/**
 * Read-only view for diagnostics from DevTools (`cliws.tabs()`): what each tab
 * runs and the text on its screen. Never writes to a session.
 */
function exposeDiagnostics() {
  const screenOf = (pane) => (pane?.session ? quietly(() => pane.session.screenText()) ?? '' : '');
  Object.defineProperty(window, 'cliws', {
    value: Object.freeze({
      documents: () => review.documents(),
      tabs: () =>
        state.tabs.map((tab, index) => {
          const time = clock();
          const focused = tab.panes[tab.focus] ?? tab.panes[0];
          return {
            index,
            active: index === state.active,
            name: tabTitle(tab),
            customName: tab.name,
            layout: tab.layout,
            focus: tab.focus,
            // The focused pane's program title, exit code and screen.
            title: focused?.session ? quietly(() => focused.session.title) ?? '' : '',
            dir: tab.target.dir,
            running: isRunning(tab),
            exitCode: focused?.session?.exitCode ?? null,
            activity: tabActivity(tab, time),
            screen: screenOf(focused),
            panes: tab.panes.map((pane, i) => ({
              index: i,
              focused: i === tab.focus,
              launch: pane.launch ? launchLabel(pane.launch) : null,
              name: pane.name,
              text: paneText(pane),
              header: pane.header.textContent,
              title: pane.programTitle,
              running: paneRunning(pane),
              exitCode: pane.session?.exitCode ?? null,
              activity: paneActivity(pane, time),
              error: pane.error,
              screen: screenOf(pane),
              size: pane.session?.size ?? null,
            })),
          };
        }),
    }),
  });
}

start().catch((err) => showMessage(`CLI Workspaces couldn't start: ${errorText(err)}`, 'bad', 60000));
