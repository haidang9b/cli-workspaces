// The termdock window: state, the workspace sidebar, session tabs, the status
// bar, keyboard shortcuts, and the wiring between them. See README.md
// ("app.js (agent C)") for the contract with the other modules.
//
// Hard rules (CLAUDE.md):
// - This module never writes to a session. Only TerminalSession forwards what
//   the user types; nothing here sends keys, prompts or commands.
// - Workspace names, folders, profile names, program titles and error messages
//   are untrusted text: they go into the DOM through textContent only.
// - No network, no secrets, no inline handlers (CSP).

import { api } from './api.js';
import { showMenu, confirmDialog, workspaceDialog, isDialogOpen } from './dialogs.js';
import { TerminalSession } from './terminals.js';
import { initTitlebar, setContextTitle } from './titlebar.js';

// ---------------------------------------------------------------------------
// Settings

const FONT_SIZE = { initial: 14, min: 9, max: 28 };
const STORAGE = { fontSize: 'termdock.fontSize', sidebarHidden: 'termdock.sidebarHidden' };

const MESSAGE_MS = 6000; // how long a status message stays
const BADGE_MS = 500; // tab badges and "seen" marking
const GIT_POLL_MS = 3000; // git status in the corner
const OVERVIEW_MS = 30000; // workspaces, tools, profiles
const FIT_DELAY_MS = 60; // debounce for re-fitting after the terminal area resizes
const DOUBLE_CLICK_MS = 250; // a click on a workspace waits this long for a second click
const PENDING_EXIT_MS = 10000; // keep an exit for a not-yet-known session id this long

const TONES = new Set(['good', 'warn', 'bad', 'info']);

/** Status bar hints: each entry is one or more key combos and what they do. */
const HINTS = [
  { combos: [['Ctrl', 'Shift', 'T']], text: 'new session' },
  { combos: [['Ctrl', 'Tab']], text: 'next tab' },
  { combos: [['Ctrl', 'Shift', 'W']], text: 'close' },
  { combos: [['Ctrl', 'Shift', 'N']], text: 'new workspace' },
  { combos: [['Ctrl', '='], ['Ctrl', '-']], text: 'text size' },
];

/** Tab badge per TerminalSession activity (plus 'exited'). */
const BADGES = {
  seen: { className: '', text: '', title: '' },
  busy: { className: 'busy', text: '…', title: 'Working' },
  waiting: { className: 'waiting', text: '●', title: 'Waiting for you' },
  exited: { className: 'exited', text: '✕', title: 'Exited' },
};

const NO_WORKSPACES_TEXT =
  'No workspaces yet. Click "+ New workspace" (Ctrl+Shift+N) to save a folder you work in, ' +
  'or press Ctrl+Shift+T to open a session in any folder.';

const TEXT_INPUT_TYPES = new Set(['text', 'search', 'url', 'email', 'tel', 'number', 'password']);

// The clock passed to TerminalSession.activity() / markSeen(). Keep it in one place.
const clock = () => Date.now();

// ---------------------------------------------------------------------------
// DOM and state

const byId = (id) => document.getElementById(id);

const dom = {
  sidebar: byId('sidebar'),
  wsCount: byId('ws-count'),
  newWorkspace: byId('new-workspace'),
  workspaceList: byId('workspace-list'),
  tabs: byId('tabs'),
  newTab: byId('new-tab'),
  terminalHost: byId('terminal-host'),
  welcome: byId('welcome'),
  welcomeText: byId('welcome-text'),
  statusLeft: byId('status-left'),
  statusRight: byId('status-right'),
};

const WELCOME_TEXT = dom.welcomeText.textContent;

const state = {
  /** Last answer of api.overview(), normalized; null until the first one arrives. */
  overview: null,
  /** The workspaces as JSON, without `used`: when unchanged, the sidebar is updated in place. */
  sidebarKey: null,
  overviewSeq: 0,
  configErrorShown: null,

  /** { tabId, session, target: { dir, workspace, name, symbol, hex }, launch, pane, closed, programTitle } */
  tabs: [],
  active: -1,
  nextTabId: 1,

  /** Name of the selected workspace in the sidebar, or null. */
  selected: null,
  fontSize: loadFontSize(),
  sidebarHidden: readStorage(STORAGE.sidebarHidden) === 'true',

  message: null, // { text, tone }
  messageTimer: 0,
  git: { busy: false, again: false, shownDir: null, shownKey: null },
  /** Session exits that arrived before their tab knew its session id: id -> { code, at }. */
  pendingExits: new Map(),
  clickTimer: 0,
  fitTimer: 0,
  quitAsking: false,
};

// ---------------------------------------------------------------------------
// Small helpers

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = String(text);
  return node;
}

/** Errors from `invoke` are plain strings; TerminalSession throws Error. */
function errorText(err) {
  if (typeof err === 'string') return err;
  if (err instanceof Error) return err.message || String(err);
  if (err && typeof err.message === 'string') return err.message;
  return String(err ?? 'Something went wrong.');
}

/** Only well-formed #RRGGBB values reach a style property. */
function cssColor(hex) {
  return typeof hex === 'string' && /^#[0-9a-fA-F]{6}$/.test(hex) ? hex : null;
}

/** Last component of a folder path ("D:\code\api" -> "api", "C:\" -> "C:"). */
function folderName(dir) {
  const parts = String(dir).split(/[\\/]+/).filter(Boolean);
  return parts.length ? parts[parts.length - 1] : String(dir);
}

function readStorage(key) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeStorage(key, value) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Storage can be unavailable; the setting then just isn't remembered.
  }
}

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
  if (state.selected !== null && !findWorkspace(state.selected)) state.selected = null;

  // Rebuilding the list under the mouse can swallow a click, so only rebuild it
  // when something other than the "used" times changed.
  const key = JSON.stringify(overview.workspaces.map(({ used: _used, ...rest }) => rest));
  if (key !== state.sidebarKey) {
    state.sidebarKey = key;
    renderSidebar();
  } else {
    updateUsedTimes();
    updateSelection();
  }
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
  }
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

function menuItem({ label, value, detail, disabled, icon, separatorBefore }) {
  const item = { label, value };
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

/** The Open menu's items: Shell, each tool, each profile. Values are `launch` objects. */
function launchItems(overview) {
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
  return items;
}

/** The Open menu for a folder: pick a shell, a tool or a profile, and open a tab there. */
async function openLaunchMenu(target, anchor) {
  const overview = await ensureOverview();
  if (folderMissing(target)) return;
  const launch = await showMenu({ anchor, title: target.name, subtitle: target.dir, items: launchItems(overview) });
  if (launch) await openTab(target, launch);
}

/** "+" in the tab bar: a folder (picked or a workspace), then the Open menu. */
async function newSessionMenu(anchor) {
  const overview = await ensureOverview();
  const items = [menuItem({ label: 'Choose a folder…', value: { pick: true } })];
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
  const choice = await showMenu({ anchor, title: 'New session', subtitle: 'Where should it start?', items });
  if (!choice) return;

  let target;
  if (choice.pick) {
    const dir = await api.pickFolder(overview.startDir || null);
    if (!dir) return;
    target = folderTarget(dir);
  } else {
    const ws = findWorkspace(choice.workspace);
    if (!ws) throw new Error(`The workspace ${choice.workspace} is gone.`);
    target = workspaceTarget(ws);
  }
  await openLaunchMenu(target, anchor);
}

/** ⋯ / right-click on a workspace: Open…, Edit…, Remove…. */
async function manageWorkspace(name, anchor) {
  const ws = findWorkspace(name);
  if (!ws) return;
  const choice = await showMenu({
    anchor,
    title: ws.name,
    subtitle: ws.dir,
    items: [
      menuItem({ label: 'Open…', value: 'open', detail: 'Enter' }),
      menuItem({ label: 'Edit…', value: 'edit', detail: 'F2' }),
      menuItem({ label: 'Remove…', value: 'remove', detail: 'Del', separatorBefore: true }),
    ],
  });
  if (choice === 'open') {
    const current = findWorkspace(name);
    if (current) await openLaunchMenu(workspaceTarget(current), workspaceItemByName(name) ?? anchor);
  } else if (choice === 'edit') {
    await editWorkspace(name);
  } else if (choice === 'remove') {
    await removeWorkspace(name);
  }
}

// ---------------------------------------------------------------------------
// Workspace actions

function folderPicker(overview) {
  return (start) => api.pickFolder(start || overview.startDir || null);
}

async function newWorkspace() {
  const overview = await ensureOverview();
  const defaultDir = activeTab()?.target.dir ?? overview.startDir ?? '';
  let savedName = null;
  const saved = await workspaceDialog({
    overview,
    existing: null,
    defaultDir,
    pickFolder: folderPicker(overview),
    save: async (values) => {
      // Rejects with the backend's error string, which the dialog shows.
      await api.saveWorkspace({ ...values, original: null });
      savedName = String(values.name).trim();
    },
  });
  if (!saved || !savedName) return;
  state.selected = savedName;
  await refreshOverview();
  updateSelection({ scroll: true });
  if (!activeTab()) refreshGit();
  showMessage(`Saved workspace ${savedName}. Click it to open a shell or a CLI there.`, 'good');
}

async function editWorkspace(name) {
  const overview = await ensureOverview();
  const existing = findWorkspace(name);
  if (!existing) return;
  let savedName = null;
  const saved = await workspaceDialog({
    overview,
    existing,
    defaultDir: existing.dir,
    pickFolder: folderPicker(overview),
    save: async (values) => {
      await api.saveWorkspace({ ...values, original: existing.name });
      savedName = String(values.name).trim();
    },
  });
  if (!saved || !savedName) return;
  if (savedName !== name) renameTabTargets(name, savedName);
  state.selected = savedName;
  await refreshOverview();
  renderTabs();
  updateSelection({ scroll: true });
  if (!activeTab()) refreshGit();
  showMessage(`Saved workspace ${savedName}.`, 'good');
}

async function removeWorkspace(name) {
  const ok = await confirmDialog({
    title: 'Remove workspace',
    message: `Remove workspace ${name}? The folder itself is not touched.`,
    confirmLabel: 'Remove',
    danger: true,
  });
  if (!ok) return;
  const before = state.overview?.workspaces ?? [];
  const index = before.findIndex((ws) => ws.name === name);
  try {
    await api.removeWorkspace(name);
  } catch (err) {
    showMessage(`Couldn't remove ${name}: ${errorText(err)}`, 'bad');
    return;
  }
  if (state.selected === name) {
    const neighbor = before[index + 1] ?? before[index - 1] ?? null;
    state.selected = neighbor ? neighbor.name : null;
  }
  await refreshOverview();
  updateSelection({ scroll: true });
  if (!activeTab()) refreshGit();
  showMessage(`Removed workspace ${name}. The folder itself was not touched.`, 'good');
}

// ---------------------------------------------------------------------------
// Sidebar

function workspaceItem(ws, index) {
  const item = el('li', ws.exists === false ? 'workspace-item missing' : 'workspace-item');
  item.id = `workspace-item-${index}`;
  item.dataset.name = ws.name;
  item.setAttribute('role', 'option');
  item.setAttribute('aria-selected', 'false');
  const hex = cssColor(ws.hex);
  if (hex) item.style.setProperty('--ws-color', hex);
  item.title = ws.exists === false ? `${ws.dir}\nThis folder doesn't exist anymore.` : ws.dir;

  const more = el('button', 'ws-more icon-button', '⋯');
  more.type = 'button';
  more.tabIndex = -1;
  more.title = 'Edit or remove';

  item.append(
    el('span', 'ws-icon', ws.symbol || ''),
    el('span', 'ws-name', ws.name),
    el('span', 'ws-used', ws.used || ''),
    more,
  );
  return item;
}

function renderSidebar() {
  const workspaces = state.overview?.workspaces ?? [];
  dom.wsCount.textContent = String(workspaces.length);
  dom.workspaceList.replaceChildren(...workspaces.map(workspaceItem));
  updateSelection();
}

/** Only the "used" times changed: update them without rebuilding the list. */
function updateUsedTimes() {
  for (const item of dom.workspaceList.children) {
    const ws = findWorkspace(item.dataset.name);
    const span = item.querySelector('.ws-used');
    const used = ws?.used || '';
    if (span && span.textContent !== used) span.textContent = used;
  }
}

function workspaceItemByName(name) {
  for (const item of dom.workspaceList.children) {
    if (item.dataset.name === name) return item;
  }
  return null;
}

/** Applies `state.selected` to the existing items (no rebuild, so clicks aren't disturbed). */
function updateSelection({ scroll = false } = {}) {
  let selectedItem = null;
  for (const item of dom.workspaceList.children) {
    const on = item.dataset.name === state.selected;
    item.classList.toggle('selected', on);
    item.setAttribute('aria-selected', String(on));
    if (on) selectedItem = item;
  }
  if (selectedItem) {
    dom.workspaceList.setAttribute('aria-activedescendant', selectedItem.id);
    if (scroll) selectedItem.scrollIntoView({ block: 'nearest' });
  } else {
    dom.workspaceList.removeAttribute('aria-activedescendant');
  }
}

function selectWorkspace(name, { scroll = false } = {}) {
  const changed = state.selected !== name;
  state.selected = name;
  updateSelection({ scroll });
  if (changed && !activeTab()) refreshGit();
}

function cancelPendingMenu() {
  clearTimeout(state.clickTimer);
  state.clickTimer = 0;
}

async function openShellIn(name) {
  const ws = findWorkspace(name);
  if (ws) await openTab(workspaceTarget(ws), { kind: 'shell' });
}

function onWorkspaceClick(event) {
  const item = event.target.closest('.workspace-item');
  if (!item || !dom.workspaceList.contains(item)) return;
  const name = item.dataset.name;
  cancelPendingMenu();
  selectWorkspace(name);

  const more = event.target.closest('.ws-more');
  if (more) {
    run(() => manageWorkspace(name, more));
    return;
  }
  if (event.detail === 2) {
    // Double-click: a shell right away (the Open menu of the first click never opened).
    run(() => openShellIn(name));
    return;
  }
  if (event.detail > 2) return;
  // Wait briefly for a second click before opening the Open menu, so a
  // double-click doesn't open a menu over the item it is aimed at.
  state.clickTimer = setTimeout(() => {
    state.clickTimer = 0;
    if (isDialogOpen()) return;
    const current = workspaceItemByName(name);
    const ws = findWorkspace(name);
    if (current && ws) run(() => openLaunchMenu(workspaceTarget(ws), current));
  }, DOUBLE_CLICK_MS);
}

function onWorkspaceMouseDown(event) {
  // The ⋯ button shouldn't take focus; keep it on the list for ↑/↓/F2/Delete.
  if (event.target.closest('.ws-more')) {
    event.preventDefault();
    dom.workspaceList.focus({ preventScroll: true });
  }
}

function onWorkspaceContextMenu(event) {
  event.preventDefault();
  cancelPendingMenu();
  const item = event.target.closest('.workspace-item');
  if (item && dom.workspaceList.contains(item)) {
    const name = item.dataset.name;
    selectWorkspace(name);
    run(() => manageWorkspace(name, { x: event.clientX, y: event.clientY }));
    return;
  }
  // Menu key or Shift+F10 on the list: the selected workspace.
  const selected = state.selected !== null ? workspaceItemByName(state.selected) : null;
  if (selected) {
    const name = state.selected;
    run(() => manageWorkspace(name, selected));
  }
}

function onWorkspaceKeyDown(event) {
  if (event.target !== dom.workspaceList) return;
  if (event.ctrlKey || event.altKey || event.metaKey) return;
  const workspaces = state.overview?.workspaces ?? [];
  if (!workspaces.length) return;
  const index = workspaces.findIndex((ws) => ws.name === state.selected);
  const last = workspaces.length - 1;
  const select = (i) => selectWorkspace(workspaces[i].name, { scroll: true });
  const selectedName = index >= 0 ? workspaces[index].name : null;

  switch (event.key) {
    case 'ArrowDown':
      select(index < 0 ? 0 : Math.min(index + 1, last));
      break;
    case 'ArrowUp':
      select(index < 0 ? last : Math.max(index - 1, 0));
      break;
    case 'Home':
      select(0);
      break;
    case 'End':
      select(last);
      break;
    case 'Enter':
      if (selectedName !== null) {
        cancelPendingMenu();
        const item = workspaceItemByName(selectedName);
        run(() => openLaunchMenu(workspaceTarget(workspaces[index]), item ?? dom.workspaceList));
      }
      break;
    case 'F2':
      if (selectedName !== null) run(() => editWorkspace(selectedName));
      break;
    case 'Delete':
      if (selectedName !== null) run(() => removeWorkspace(selectedName));
      break;
    default:
      return;
  }
  event.preventDefault();
}

// ---------------------------------------------------------------------------
// Tabs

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

function tabBySession(id) {
  return state.tabs.find((tab) => sameId(tab.session?.sessionId, id)) ?? null;
}

function launchLabel(launch) {
  if (launch.kind !== 'tool') return 'shell';
  return launch.profile ? `${launch.tool}:${launch.profile}` : launch.tool;
}

function tabTitle(tab) {
  return `${tab.target.name}: ${launchLabel(tab.launch)}`;
}

/** The folder, plus the program's own title (OSC 0/2) when it set one. */
function tabTooltip(tab) {
  const title = tab.programTitle || quietly(() => tab.session?.title) || '';
  return title ? `${tab.target.dir}\n${title}` : tab.target.dir;
}

function isRunning(tab) {
  return Boolean(quietly(() => tab.session?.running));
}

function tabElement(tab, active) {
  const element = el('div', active ? 'tab active' : 'tab');
  element.setAttribute('role', 'tab');
  element.setAttribute('aria-selected', String(active));
  element.dataset.id = String(tab.tabId);
  if (tab.target.hex) element.style.setProperty('--ws-color', tab.target.hex);
  element.title = tabTooltip(tab);

  if (tab.target.symbol) element.append(el('span', 'tab-icon', tab.target.symbol));
  element.append(el('span', 'tab-title', tabTitle(tab)), el('span', 'tab-badge'));

  const close = el('button', 'tab-close icon-button', '×');
  close.type = 'button';
  close.tabIndex = -1;
  close.title = 'Close (Ctrl+Shift+W)';
  element.append(close);
  return element;
}

function renderTabs() {
  dom.tabs.replaceChildren(...state.tabs.map((tab, index) => tabElement(tab, index === state.active)));
  updateBadges();
  const current = activeTab();
  setContextTitle(current ? `${tabTitle(current)} — ${current.target.dir}` : '');
  const active = activeTab();
  const element = active ? tabElementFor(active) : null;
  if (element) element.scrollIntoView({ block: 'nearest', inline: 'nearest' });
}

function tabActivity(tab, time) {
  const session = tab.session;
  if (!session) return 'seen';
  return (
    quietly(() => {
      if (!session.running && session.exitCode !== null && session.exitCode !== undefined) return 'exited';
      return session.activity(time);
    }) ?? 'seen'
  );
}

function paintBadge(element, tab, time) {
  const kind = tabActivity(tab, time);
  const badge = BADGES[kind] ?? BADGES.seen;
  element.classList.toggle('exited', kind === 'exited');
  const span = element.querySelector('.tab-badge');
  if (!span) return;
  const className = badge.className ? `tab-badge ${badge.className}` : 'tab-badge';
  if (span.className !== className) span.className = className;
  if (span.textContent !== badge.text) span.textContent = badge.text;
  const title = kind === 'exited' ? `Exited with code ${tab.session.exitCode}` : badge.title;
  if (span.title !== title) span.title = title;
}

/** Updates badges in place (never rebuilds the tab bar, so clicks aren't lost). */
function updateBadges() {
  const time = clock();
  const active = activeTab();
  if (active?.session && document.hasFocus()) quietly(() => active.session.markSeen(time));
  for (const element of dom.tabs.children) {
    const tab = tabFor(element);
    if (tab) paintBadge(element, tab, time);
  }
}

function renderWelcome() {
  dom.welcome.hidden = state.tabs.length > 0;
  const none = state.overview !== null && state.overview.workspaces.length === 0;
  const text = none ? NO_WORKSPACES_TEXT : WELCOME_TEXT;
  if (dom.welcomeText.textContent !== text) dom.welcomeText.textContent = text;
}

/** With no tabs, focus goes to the workspace list (or the "+" button when the sidebar is hidden). */
function focusHome() {
  if (!state.sidebarHidden) dom.workspaceList.focus({ preventScroll: true });
  else dom.newTab.focus({ preventScroll: true });
}

function activateTab(index) {
  const next = state.tabs[index];
  if (!next) return;
  const previous = activeTab();
  state.active = index;
  if (previous && previous !== next) safely('Hiding a tab', () => previous.session.hide());
  safely('Showing a tab', () => next.session.show());
  if (document.hasFocus()) quietly(() => next.session.markSeen(clock()));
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

/** Opens a tab: a pane, a TerminalSession, show it, then start the program. */
async function openTab(target, launch) {
  if (folderMissing(target)) return;
  const previous = activeTab();
  const pane = el('div', 'terminal-pane');
  pane.hidden = true;
  dom.terminalHost.append(pane);

  const tab = {
    tabId: state.nextTabId++,
    session: null,
    target: { ...target },
    launch,
    pane,
    closed: false,
    programTitle: '',
  };
  try {
    tab.session = new TerminalSession({
      api,
      pane,
      dir: target.dir,
      workspace: target.workspace,
      launch,
      fontSize: state.fontSize,
      windowsBuild: state.overview?.windowsBuild ?? null,
      onExit: (code) => onTabExit(tab, code),
      onCloseRequest: () => run(() => closeTab(tab, { ask: false })),
      onTitle: (title) => onTabTitle(tab, title),
    });
  } catch (err) {
    pane.remove();
    showMessage(`Couldn't open ${tabTitle(tab)}: ${errorText(err)}`, 'bad');
    return;
  }

  state.tabs.push(tab);
  activateTab(state.tabs.length - 1);

  try {
    await tab.session.start();
  } catch (err) {
    if (tab.closed) return; // closed while starting; nothing to report
    const wasActive = activeTab() === tab;
    removeTab(tab);
    // Back to where the user was, unless they already moved on to another tab.
    if (wasActive && previous && state.tabs.includes(previous)) activateTab(state.tabs.indexOf(previous));
    showMessage(`Couldn't start ${tabTitle(tab)}: ${errorText(err)}`, 'bad');
    return;
  }

  if (tab.closed) {
    // Closed while it was starting: make sure the new session ends too.
    quietly(() => tab.session.close());
    return;
  }
  deliverPendingExits();
  if (activeTab() === tab && !isDialogOpen()) quietly(() => tab.session.focus());
  // The backend marked the workspace as used: refresh the recent-first order.
  if (target.workspace) run(refreshOverview);
}

/** Removes a tab right away (ends its session). */
function removeTab(tab) {
  const index = state.tabs.indexOf(tab);
  if (index < 0) return;
  tab.closed = true;
  safely('Closing a session', () => tab.session?.close());
  tab.pane.remove();
  state.tabs.splice(index, 1);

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

/** Closes a tab, asking first when its program is still running. */
async function closeTab(tab, { ask = true } = {}) {
  if (!state.tabs.includes(tab)) return;
  if (ask && isRunning(tab)) {
    const ok = await confirmDialog({
      title: 'End session',
      message: `End ${tabTitle(tab)}? It's still running.`,
      confirmLabel: 'End',
      danger: true,
    });
    if (!ok) return;
  }
  removeTab(tab);
}

async function closeActiveTab() {
  const tab = activeTab();
  if (tab) await closeTab(tab);
}

function onTabExit(tab, code) {
  updateBadges();
  const exitCode = code ?? quietly(() => tab.session?.exitCode);
  if (tab !== activeTab() || !document.hasFocus()) {
    showMessage(`${tabTitle(tab)} exited with code ${exitCode}.`, exitCode === 0 ? 'info' : 'warn');
  }
}

function onTabTitle(tab, title) {
  tab.programTitle = typeof title === 'string' ? title : '';
  const element = tabElementFor(tab);
  if (element) element.title = tabTooltip(tab);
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
  const tab = tabBySession(id);
  if (tab) {
    safely('Session exit', () => tab.session.handleExit(code));
    return;
  }
  // The exit can arrive before start() has resolved with the id: keep it for a moment.
  state.pendingExits.set(String(id), { code, at: clock() });
}

function deliverPendingExits() {
  if (!state.pendingExits.size) return;
  const time = clock();
  for (const [id, { code, at }] of state.pendingExits) {
    const tab = tabBySession(id);
    if (tab) {
      state.pendingExits.delete(id);
      safely('Session exit', () => tab.session.handleExit(code));
    } else if (time - at > PENDING_EXIT_MS) {
      state.pendingExits.delete(id);
    }
  }
}

// ---------------------------------------------------------------------------
// Status bar

function showMessage(text, tone = 'info', ms = MESSAGE_MS) {
  clearTimeout(state.messageTimer);
  state.message = { text: String(text), tone: TONES.has(tone) ? tone : 'info' };
  state.messageTimer = setTimeout(() => {
    state.message = null;
    renderStatusLeft();
  }, ms);
  renderStatusLeft();
}

function hintNodes() {
  const nodes = [];
  HINTS.forEach((hint, index) => {
    if (index) nodes.push(document.createTextNode(' · '));
    hint.combos.forEach((combo, comboIndex) => {
      if (comboIndex) nodes.push(document.createTextNode(' / '));
      combo.forEach((key, keyIndex) => {
        if (keyIndex) nodes.push(document.createTextNode('+'));
        nodes.push(el('kbd', null, key));
      });
    });
    nodes.push(document.createTextNode(` ${hint.text}`));
  });
  return nodes;
}

function renderStatusLeft() {
  if (state.message) {
    const { text, tone } = state.message;
    const span = el('span', `status-message tone-${tone}`, text);
    span.title = text;
    dom.statusLeft.replaceChildren(span);
  } else {
    dom.statusLeft.replaceChildren(...hintNodes());
  }
}

/** The folder whose git status the corner shows: the active tab's, else the selected workspace's. */
function gitDir() {
  const tab = activeTab();
  if (tab) return tab.target.dir;
  const ws = state.selected !== null ? findWorkspace(state.selected) : null;
  return ws ? ws.dir : null;
}

/** result: undefined = nothing to show (yet), null = not a repository, else the git view. */
function renderGit(dir, result, error = null) {
  const key = JSON.stringify([dir, result ?? null, result === undefined, error]);
  state.git.shownDir = dir;
  if (key === state.git.shownKey) return;
  state.git.shownKey = key;
  dom.statusRight.title = dir ?? '';

  if (!dir || result === undefined) {
    dom.statusRight.replaceChildren();
  } else if (error !== null) {
    const span = el('span', 'git-none', 'git status unavailable');
    span.title = error;
    dom.statusRight.replaceChildren(span);
  } else if (result === null) {
    dom.statusRight.replaceChildren(el('span', 'git-none', 'not a git repository'));
  } else {
    const tone = TONES.has(result.tone) ? result.tone : 'warn';
    dom.statusRight.replaceChildren(
      el('span', 'git-repo', result.repo ?? ''),
      document.createTextNode(' '),
      el('span', `git-status tone-${tone}`, result.status ?? ''),
    );
  }
}

/** Asks for the git status of gitDir(). One request at a time; stale answers are dropped. */
async function refreshGit() {
  const dir = gitDir();
  // Another folder now: clear the old folder's status right away.
  if (dir !== state.git.shownDir) renderGit(dir, undefined);
  if (state.git.busy) {
    state.git.again = true;
    return;
  }
  if (!dir) return;

  state.git.busy = true;
  try {
    const result = await api.gitStatus(dir);
    if (gitDir() === dir) renderGit(dir, result ?? null);
  } catch (err) {
    if (gitDir() === dir) renderGit(dir, null, errorText(err));
  } finally {
    state.git.busy = false;
    if (state.git.again) {
      state.git.again = false;
      refreshGit();
    }
  }
}

// ---------------------------------------------------------------------------
// Text size, sidebar, layout

function setFontSize(px) {
  const size = clampFontSize(px);
  if (size !== state.fontSize) {
    state.fontSize = size;
    writeStorage(STORAGE.fontSize, String(size));
    for (const tab of state.tabs) safely('Text size', () => tab.session.setFontSize(size));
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
    if (tab) quietly(() => tab.session.focus());
    else focusHome();
  } else if (!state.sidebarHidden && !tab) {
    dom.workspaceList.focus({ preventScroll: true });
  }
}

function fitActive() {
  const tab = activeTab();
  if (tab) quietly(() => tab.session.fit());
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

/** { run, once } for a shortcut we handle, else null. `once`: ignore auto-repeat. */
function shortcutFor(event) {
  if (!event.ctrlKey || event.altKey || event.metaKey) return null;
  const { key, code, shiftKey: shift } = event;

  if (key === 'Tab') return { run: () => cycleTabs(shift ? -1 : 1) };
  if (!shift) {
    const digit = /^Digit([1-9])$/.exec(code);
    if (digit) return { run: () => activateTab(Number(digit[1]) - 1) };
    if (code === 'Digit0' || code === 'Numpad0') return { run: resetFontSize };
    if (key === 'PageDown') return { run: () => cycleTabs(1) };
    if (key === 'PageUp') return { run: () => cycleTabs(-1) };
  }
  if (key === '+' || key === '=' || code === 'NumpadAdd') return { run: () => changeFontSize(1) };
  // Ctrl+Shift+- is Ctrl+_ (undo in many CLIs): leave it to the terminal.
  if (code === 'NumpadSubtract' || (key === '-' && !shift)) return { run: () => changeFontSize(-1) };
  if (shift) {
    switch (letterOf(event)) {
      case 'T':
        return { once: true, run: () => newSessionMenu(dom.newTab) };
      case 'W':
        return { once: true, run: closeActiveTab };
      case 'N':
        return { once: true, run: newWorkspace };
      case 'B':
        return { once: true, run: toggleSidebar };
      default:
        return null;
    }
  }
  return null;
}

function isReloadKey(event) {
  if (event.key === 'F5') return true;
  return event.ctrlKey && !event.altKey && !event.metaKey && letterOf(event) === 'R';
}

function inTerminal(target) {
  return target instanceof Element && target.closest('.terminal-pane') !== null;
}

function onShortcut(event) {
  if (event.isComposing || isDialogOpen()) return;
  const shortcut = shortcutFor(event);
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
  updateBadges();
}

async function onConfirmQuit(running) {
  if (state.quitAsking) return;
  state.quitAsking = true;
  try {
    const count = Number(running) || 0;
    const ok = await confirmDialog({
      title: 'Quit termdock',
      message:
        count === 1
          ? 'A session is still running. Quitting ends it.'
          : `${count} sessions are still running. Quitting ends them all.`,
      confirmLabel: 'Quit',
      danger: true,
    });
    if (ok) await api.quit();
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
  window.addEventListener('unhandledrejection', (event) => showMessage(errorText(event.reason), 'bad'));

  dom.newWorkspace.addEventListener('click', () => run(newWorkspace));
  dom.newTab.addEventListener('click', () => run(() => newSessionMenu(dom.newTab)));

  dom.workspaceList.addEventListener('click', onWorkspaceClick);
  dom.workspaceList.addEventListener('mousedown', onWorkspaceMouseDown);
  dom.workspaceList.addEventListener('contextmenu', onWorkspaceContextMenu);
  dom.workspaceList.addEventListener('keydown', onWorkspaceKeyDown);

  dom.tabs.addEventListener('mousedown', onTabsMouseDown);
  dom.tabs.addEventListener('click', onTabsClick);
  dom.tabs.addEventListener('auxclick', onTabsAuxClick);

  new ResizeObserver(fitActiveSoon).observe(dom.terminalHost);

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
    if (!document.hidden) refreshGit();
  }, GIT_POLL_MS);
  setInterval(() => {
    if (!document.hidden) run(refreshOverview);
  }, OVERVIEW_MS);
}

// ---------------------------------------------------------------------------
// Start

async function start() {
  dom.statusLeft.setAttribute('aria-live', 'polite');
  applySidebar();
  renderStatusLeft();
  renderWelcome();

  // Sessions from before a page reload can't be reached anymore: end them.
  try {
    await api.resetSessions();
  } catch (err) {
    showMessage(`Couldn't end old sessions: ${errorText(err)}`, 'bad');
  }
  initTitlebar({ onToggleSidebar: toggleSidebar });
  await refreshOverview();
  // Start on the most recently used workspace, so its git status shows right away.
  if (state.selected === null && state.overview?.workspaces.length) {
    state.selected = state.overview.workspaces[0].name;
    renderSidebar();
  }
  wireEvents();
  startTimers();
  refreshGit();
  focusHome();
  exposeDiagnostics();
}

/**
 * Read-only view for diagnostics from DevTools (`termdock.tabs()`): what each tab
 * runs and the text on its screen. Never writes to a session.
 */
function exposeDiagnostics() {
  Object.defineProperty(window, 'termdock', {
    value: Object.freeze({
      tabs: () =>
        state.tabs.map((tab, index) => ({
          index,
          active: index === state.active,
          title: tab.session ? quietly(() => tab.session.title) ?? '' : '',
          dir: tab.target.dir,
          running: Boolean(tab.session?.running),
          exitCode: tab.session?.exitCode ?? null,
          activity: tabActivity(tab, clock()),
          screen: tab.session ? quietly(() => tab.session.screenText()) ?? '' : '',
        })),
    }),
  });
}

start().catch((err) => showMessage(`termdock couldn't start: ${errorText(err)}`, 'bad', 60000));
