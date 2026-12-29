// The CLI Workspaces window: the overview, menus of what to run, settings, keyboard
// shortcuts, and the wiring between the modules: the tabs, the sidebar, the status bar,
// the panel on the right. See README.md for the contract between them.
//
// Hard rules (CLAUDE.md):
// - This module never writes to a session. Only TerminalSession forwards what
//   the user types; nothing here sends keys, prompts or commands.
// - Workspace names, folders, profile names, program titles and error messages
//   are untrusted text: they go into the DOM through textContent only.
// - No network, no secrets, no inline handlers (CSP).

import { ACTIONS, action, actionFor, keyCaps } from './actions.js';
import { api } from './api.js';
import { createAttention } from './attention.js';
import { showMenu, confirmDialog, isDialogOpen } from './dialogs.js';
import { settingsDialog } from './forms.js';
import { RESUME, SHELL, folderTarget, launchItems, launchLabel, resumeItem, tabLaunches, workspaceTarget } from './launches.js';
import { setSeeThrough, setTerminalTheme } from './terminals.js';
import { onTheme, setTheme, theme, themeChoice } from './theme.js';
import { initTitlebar } from './titlebar.js';
import { icon } from './icons.js';
import { createJump } from './jump.js';
import { createReview } from './review.js';
import { createLastTabs } from './lasttabs.js';
import { cssColor, errorText, readStorage, setText, writeStorage } from './parts.js';
import { choiceDialog } from './prompts.js';
import { pickSavedSession } from './resume.js';
import { configSyncDialog } from './sync.js';
import { shortcutsDialog } from './shortcuts.js';
import { RECENT_SHOWN, createSidebar } from './sidebar.js';
import { initSidebarWidth } from './sidebarwidth.js';
import { createStartScreen } from './startscreen.js';
import { createStatusBar } from './statusbar.js';
import { clock, createTabs } from './tabs.js';
import { initTooltips } from './tooltip.js';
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

const NO_WORKSPACES_TEXT =
  'No workspaces yet. Make one for a folder you work in, or open any folder without saving it.';

const TEXT_INPUT_TYPES = new Set(['text', 'search', 'url', 'email', 'tel', 'number', 'password']);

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
  newTab: byId('new-tab'),
  tabLayout: byId('tab-layout'),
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

  /** True while the settings dialog previews a look; overview refreshes then leave it alone. */
  previewing: false,
  fontSize: loadFontSize(),
  /** Whether the taskbar button flashes when a session starts waiting. */
  flashTaskbar: readStorage(STORAGE.flashTaskbar) !== 'false',
  sidebarHidden: readStorage(STORAGE.sidebarHidden) === 'true',

  quitAsking: false,
};

/** The status bar: sessions, messages, git (statusbar.js). */
const statusBar = createStatusBar({
  api,
  host: {
    dir: gitDir,
    goToWaiting: () => run(tabs.goToWaiting),
    showBranches: () => review.checkout(),
    showChanges: () => review.show('changes'),
  },
});
const { showMessage } = statusBar;

/** The session tabs and their panes (tabs.js). */
const tabs = createTabs({
  api,
  fontSize: state.fontSize,
  host: {
    overview: () => state.overview,
    findWorkspace,
    refreshOverview,
    folderMissing,
    resumeSaved,
    saveFolderAsWorkspace: (dir) => sidebar.saveFolderAsWorkspace(dir),
    reopenClosed: () => lastTabs.reopenClosed(),
    openFile: (dir, path, at) => review.openFile(dir, path, at),
    tabShown: (tab) => sidebar.tabShown(tab),
    frontChanged() {
      renderWelcome();
      refreshGit();
    },
    tabsChanged() {
      sidebar.placeTabs();
      updateBadges();
      lastTabs.changed();
    },
    tabRetitled: (tab) => sidebar.paintTab(tab),
    tabClosing: (remembered, place) => lastTabs.closing(remembered, place),
    tabClosed(tab) {
      sidebar.tabClosed(tab);
      jump.refresh();
    },
    updateBadges,
    focusHome,
    run,
    message: showMessage,
  },
});

/** The workspaces, folders and open tabs on the left (sidebar.js). */
const sidebar = createSidebar({
  api,
  host: {
    overview: () => state.overview,
    ensureOverview,
    refreshOverview,
    findWorkspace,
    samePath,
    tabs: tabs.list,
    activeTab: tabs.active,
    tabText: tabs.rowText,
    layoutText(ws) {
      const { info, panes } = tabs.savedLayout(ws);
      return `${info.name} (${panes.map(launchLabel).join(', ')})`;
    },
    clock,
    waitingTabs: tabs.waiting,
    paintBadge: tabs.paintBadge,
    paintDot: tabs.paintDot,
    openMenu: (ws, anchor) => openLaunchMenu(workspaceTarget(ws), anchor),
    openFolderMenu: (dir, anchor) => openLaunchMenu(folderTarget(dir), anchor),
    openWorkspace: tabs.openWorkspace,
    openFolder,
    showTab: tabs.show,
    renameTab(tab) {
      tabs.show(tab);
      tabs.rename(tab);
    },
    closeTab: tabs.close,
    tabMenu: tabs.menu,
    renameWorkspace: tabs.renameWorkspace,
    adoptTabs: tabs.adopt,
    renderTabs: tabs.draw,
    selectionChanged() {
      if (!tabs.active()) refreshGit();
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
    resized: () => tabs.fitSoon(),
    focusTerminal,
    workspaceAt: () => (tabs.active() ? tabs.active().target.workspace : sidebar.selectedWorkspace()),
    openMenu: (dir, anchor) => openLaunchMenu(targetForDir(dir), anchor),
    sessionsIn: (dir) => tabs.list().filter((tab) => isInside(tab.target.dir, dir)).length,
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
    tabs: tabs.remembered,
    describe(tab) {
      const ws = tab.workspace ? findWorkspace(tab.workspace) : null;
      const target = ws ? workspaceTarget(ws) : targetForDir(tab.dir);
      return { place: target.name, ran: tabLaunches({ target, panes: tab.panes }), symbol: target.symbol, hex: target.hex };
    },
    open: tabs.reopen,
  },
});

/** The box behind Ctrl+Shift+P: go to a tab, a workspace, a recent folder or a file by name (jump.js). */
const jump = createJump({
  host: {
    tabs: () =>
      tabs.list().map((tab) => ({
        id: tab.tabId,
        name: tabs.title(tab),
        workspace: tab.target.name,
        dir: tab.target.dir,
        programs: tabs.programs(tab),
        symbol: tab.target.symbol,
        hex: tab.target.hex,
        waiting: tabs.activity(tab, clock()) === 'waiting',
        active: tab === tabs.active(),
        lastUsed: tab.lastUsed,
      })),
    workspaces: () => (state.overview?.workspaces ?? []).map((ws) => ({ ...workspaceTarget(ws), folder: ws.folder })),
    recentDirs: () => state.overview?.recentDirs ?? [],
    hasTab: (id) => tabs.list().some((tab) => tab.tabId === id),
    showTab: (id) => tabs.show(tabs.list().find((tab) => tab.tabId === id)),
    openWorkspace(name) {
      const ws = findWorkspace(name);
      if (!ws) throw new Error(`The workspace ${name} is gone.`);
      return openLaunchMenu(workspaceTarget(ws), null);
    },
    openRecent: (dir) => sidebar.openRecent(dir, null),
    actions: () => ACTIONS.filter((one) => !one.hidden && (one.needs !== 'tab' || tabs.active())),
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

// ---------------------------------------------------------------------------
// Overview (workspaces, tools, profiles, ...)

function normalizeOverview(raw) {
  const overview = raw && typeof raw === 'object' ? raw : {};
  const list = (value) => (Array.isArray(value) ? value : []);
  return {
    ...overview,
    workspaces: list(overview.workspaces),
    tools: list(overview.tools),
    asides: list(overview.asides),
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
  tabs.followWorkspaces();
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

function workspaceIcon(ws) {
  if (!ws.symbol) return null;
  const hex = cssColor(ws.hex);
  return hex ? { symbol: ws.symbol, hex } : { symbol: ws.symbol };
}

/** The Open menu for a workspace or folder. Resolves to true when something was opened. */
async function openLaunchMenu(target, anchor) {
  const overview = await ensureOverview();
  if (folderMissing(target)) return false;
  const ws = target.workspace ? findWorkspace(target.workspace) : null;
  const items = launchItems(overview, ws);
  if (ws?.hasLayout) {
    const { info, panes } = tabs.savedLayout(ws);
    items[0].separatorBefore = true;
    items.unshift({
      label: 'Saved layout',
      detail: `${info.name} · ${panes.map(launchLabel).join(', ')}`,
      value: { saved: ws.name },
    });
  }
  const choice = await showMenu({ anchor, title: target.name, subtitle: target.dir, items });
  if (!choice) return false;
  if (choice === RESUME) return resumeSaved(target);
  if (choice.saved) await tabs.openSavedLayout(choice.saved);
  else await tabs.open(target, choice);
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
  items.push({
    label: 'Choose a folder…',
    value: { pick: true },
    keys: action('open-folder').keys,
    heading: 'Somewhere else',
    separatorBefore: true,
  });
  overview.recentDirs.slice(0, RECENT_SHOWN).forEach((recent, index) => {
    items.push({
      label: recent.name || recent.dir,
      value: { dir: recent.dir },
      detail: recent.exists === false ? 'folder not found' : recent.dir,
      disabled: recent.exists === false,
      separatorBefore: index === 0,
    });
  });
  overview.workspaces.forEach((ws, index) => {
    items.push({
      label: ws.name,
      value: { workspace: ws.name },
      detail: ws.exists ? ws.dir : 'folder not found',
      icon: workspaceIcon(ws),
      separatorBefore: index === 0,
    });
  });
  const choice = await showMenu({ anchor, title: `New session in ${here.name}`, subtitle: here.dir, items });
  if (!choice) return;
  if (choice === RESUME) {
    await resumeSaved(here);
    return;
  }
  if (choice.here) {
    await tabs.open(here, choice.here);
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
  return tabs.active()?.target ?? (ws ? workspaceTarget(ws) : folderTarget(overview.startDir));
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
  if (pane) await tabs.startInPane(pane, picked.launch, where);
  else await tabs.open(where, picked.launch);
  return true;
}

// ---------------------------------------------------------------------------
// Opening any folder (without saving it as a workspace)

/** "Open folder" / Ctrl+Shift+O: pick a folder on disk, then what to run there. */
async function openFolder(anchor = null) {
  const overview = await ensureOverview();
  const dir = await api.pickFolder(tabs.active()?.target.dir ?? overview.startDir ?? null);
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
  const open = tabs.list().find((tab) => samePath(tab.target.dir) === samePath(dir));
  if (open) tabs.show(open);
  else await tabs.open(targetForDir(dir), SHELL);
  review.show('files');
}

// ---------------------------------------------------------------------------
// Finding

/** Ctrl+Shift+F: find in the output of the terminal that has the keyboard, or else search the sidebar. */
function find(target) {
  const pane = tabs.active()?.panes.find((pane) => pane.session && pane.content.contains(target));
  if (pane) pane.session.find();
  else sidebar.focusSearch();
}

// ---------------------------------------------------------------------------
// What the rest of the window shows of the tabs

/** The folder whose git status the corner shows: the active tab's, else the selected workspace's. */
function gitDir() {
  const tab = tabs.active();
  if (tab) return tab.target.dir;
  const ws = findWorkspace(sidebar.selectedWorkspace());
  return ws ? ws.dir : null;
}

/** Ask for its git status. */
function refreshGit() {
  review.setDir(gitDir());
  statusBar.refreshGit();
}

/** Every badge, the count in the status bar and the taskbar button, all of the same moment. */
function updateBadges() {
  const time = clock();
  tabs.paintBadges(time); // first: what the user is looking at counts as seen
  sidebar.paintBadges(time);
  const waiting = tabs.waiting(time);
  statusBar.countSessions(
    tabs.list().map((tab) => tabs.activity(tab, time)),
    waiting.map((tab) => tabs.waitingText(tab, time)),
  );
  attention.update({ tabs: waiting.length, sessions: tabs.sessions(time), away: !document.hasFocus() });
}

/** The start screen, shown while no tab is open. */
function renderWelcome() {
  dom.welcome.hidden = tabs.list().length > 0;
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
  if (!tabs.focus()) focusHome();
}

// ---------------------------------------------------------------------------
// Text size, sidebar

function setFontSize(px) {
  const size = clampFontSize(px);
  if (size !== state.fontSize) {
    state.fontSize = size;
    writeStorage(STORAGE.fontSize, String(size));
    tabs.setFontSize(size);
    review.setFontSize(size);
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
  requestAnimationFrame(tabs.fit);

  if (state.sidebarHidden && hadFocus) focusTerminal();
  else if (!state.sidebarHidden && !tabs.active()) sidebar.focus();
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
  'next-waiting': tabs.goToWaiting,
  layout: () => tabs.layoutMenu(dom.tabLayout),
  'rename-tab': () => tabs.rename(tabs.active()),
  'close-tab': () => tabs.close(tabs.active()),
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
function runAction(id, target = tabs.active()?.panes[tabs.active().focus]?.content ?? null) {
  return RUN[id](target);
}

/** { run, once } for a shortcut we handle, else null. `once`: ignore auto-repeat. */
function shortcutFor(event) {
  if (!event.ctrlKey || event.altKey || event.metaKey) return null;
  const { key, code, shiftKey: shift } = event;

  if (key === 'Tab') return { run: () => tabs.cycle(shift ? -1 : 1) };
  if (!shift) {
    if (key === ',' || code === 'Comma') return { once: true, run: RUN.settings };
    // Ctrl+F searches the sidebar too, except where it belongs to someone else: a terminal's
    // program, or another text field.
    if (letterOf(event) === 'F' && !inTerminal(event.target) && !inFiles(event.target) && !isOtherTextField(event.target)) {
      return { once: true, run: () => sidebar.focusSearch() };
    }
    const digit = /^Digit([1-9])$/.exec(code);
    if (digit) return { run: () => tabs.show(tabs.list()[Number(digit[1]) - 1]) };
    if (code === 'Digit0' || code === 'Numpad0') return { run: RUN['normal-size'] };
    if (key === 'PageDown') return { run: () => tabs.cycle(1) };
    if (key === 'PageUp') return { run: () => tabs.cycle(-1) };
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
  if (!direction || !(tabs.active()?.panes.length > 1)) return null;
  return { run: () => tabs.focusNeighbor(direction) };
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
  if (document.hasFocus()) return;
  tabs.leaving();
  updateBadges();
}

/** A click on a link in a PDF: the window stays, and shows where it leads. */
async function onLinkRefused(address) {
  const { x, y } = await api.pointer().catch(() => ({}));
  const inside = x >= 0 && y >= 0 && x < window.innerWidth && y < window.innerHeight;
  // Followed with the keyboard, the pointer can be anywhere: then the menu is in the middle.
  await showWebAddress({ api, text: address, at: inside ? { x, y } : null, message: showMessage });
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
  tabs.listen();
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
  dom.tabLayout.addEventListener('click', () => run(() => tabs.layoutMenu(dom.tabLayout)));

  api.onSessionExit(tabs.sessionExit).catch((err) => showMessage(`Couldn't watch sessions: ${errorText(err)}`, 'bad'));
  api.onConfirmQuit((running) => run(() => onConfirmQuit(running))).catch((err) =>
    showMessage(`Couldn't watch for quit: ${errorText(err)}`, 'bad'),
  );
  api.onLinkRefused((address) => run(() => onLinkRefused(address))).catch((err) =>
    showMessage(`Couldn't watch for links: ${errorText(err)}`, 'bad'),
  );
}

function startTimers() {
  setInterval(() => {
    tabs.deliverPendingExits();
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
  initSidebarWidth({ sidebar: dom.sidebar, resized: tabs.fitSoon });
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
  Object.defineProperty(window, 'cliws', {
    value: Object.freeze({
      documents: () => review.documents(),
      tabs: () => tabs.report(),
    }),
  });
}

start().catch((err) => showMessage(`CLI Workspaces couldn't start: ${errorText(err)}`, 'bad', 60000));
