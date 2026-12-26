// The sidebar: the tree of workspaces and folders with the open tabs in it, its search, the recent folders, and the menus
// and forms that make and change what is listed. Names and paths are untrusted text: they go in through textContent only.

import { action, keyCaps } from './actions.js';
import { confirmDialog, isDialogOpen, showMenu } from './dialogs.js';
import { folderDialog, workspaceDialog } from './forms.js';
import { icon } from './icons.js';
import { markedSpan, matchesWords, searchWords } from './matching.js';
import { cssColor, el, errorText, folderName, readStorage, setText, suggestWorkspaceName, writeStorage } from './parts.js';
import { setTip } from './tooltip.js';

const STORAGE = { collapsed: 'cliws.collapsedFolders', recentHidden: 'cliws.recentHidden' };
export const RECENT_SHOWN = 5; // recently opened folders listed
const DOUBLE_CLICK_MS = 250; // a click on a workspace waits this long for a second click

/**
 * `host`: what app.js provides. A tab is one of its own (see README.md).
 *   overview()                     the last answer of api.overview(), or null before the first
 *   ensureOverview(), refreshOverview()   wait for one; ask for a new one, which ends in `update()`
 *   findWorkspace(name), samePath(dir)    a path as it is compared
 *   tabs(), activeTab()
 *   tabText(tab)                   { name, tooltip } of its row
 *   layoutText(ws)                 the saved layout of a workspace: "2 side by side (shell, claude)"
 *   clock(), waitingTabs(time), paintBadge(row, tab, time), paintDot(badge, waiting)
 *   openMenu(ws, anchor), openFolderMenu(dir, anchor)   what to run there; true when something was opened
 *   openWorkspace(name), openFolder(anchor)
 *   showTab(tab), renameTab(tab), closeTab(tab), tabMenu(tab, anchor)
 *   renameWorkspace(from, to, commands)   tabs in it follow, also when only its commands ([{ from, to }]) changed names
 *   adoptTabs(dir, name)           tabs open in that directory belong to this workspace now
 *   renderTabs()
 *   selectionChanged()             another workspace is chosen, or none
 *   focusTerminal(), showSidebar()
 *   run(action), message(text, tone)
 */
export function createSidebar({ api, host }) {
  const byId = (id) => document.getElementById(id);
  const dom = {
    sidebar: byId('sidebar'),
    wsCount: byId('ws-count'),
    newWorkspace: byId('new-workspace'),
    sidebarSearch: byId('sidebar-search'),
    search: byId('ws-search'),
    searchClear: byId('ws-search-clear'),
    searchEmpty: byId('ws-search-empty'),
    newFolder: byId('new-folder'),
    openFolder: byId('open-folder'),
    workspaceList: byId('workspace-list'),
    recentSection: byId('recent-section'),
    recentToggle: byId('recent-toggle'),
    recentList: byId('recent-list'),
  };

  const state = {
    // What is chosen. At most one of the three is set, so only `setSelection` changes them.
    /** Name of the selected workspace, or null. */
    selected: null,
    /** Path of the selected folder, or null. */
    selectedFolder: null,
    /** The selected open tab (its tabId), or null. */
    selectedSession: null,
    /** The workspaces as JSON, without `used`: when unchanged, the list is updated in place. */
    listKey: null,
    /** The rows of the open tabs: tabId -> its <li>. */
    sessionRows: new Map(),
    /** Folders shown closed (paths). */
    collapsed: loadCollapsed(),
    /** The search as typed, and its words folded for matching (see matching.js); no words: no search. */
    search: { text: '', words: [] },
    /** Folders closed while searching (every folder starts open); forgotten when the search changes. */
    searchCollapsed: new Set(),
    recentHidden: readStorage(STORAGE.recentHidden) === 'true',
    recentKey: null,
    /** What's being dragged: { kind: 'workspace', name } or { kind: 'folder', path }. */
    drag: null,
    clickTimer: 0,
  };

  const findFolder = (path) => host.overview()?.folders.find((folder) => folder.path === path) ?? null;
  const tabOf = (row) => host.tabs().find((tab) => tab.tabId === Number(row.dataset.id)) ?? null;

  // ---------------------------------------------------------------------------
  // What is chosen: a workspace, a folder or an open tab

  function workspaceItemByName(name) {
    for (const item of dom.workspaceList.children) {
      if (item.dataset.kind === 'workspace' && item.dataset.name === name) return item;
    }
    return null;
  }

  function folderItemByPath(path) {
    for (const item of dom.workspaceList.children) {
      if (item.dataset.kind === 'folder' && item.dataset.folder === path) return item;
    }
    return null;
  }

  function isSelectedItem(item) {
    if (item.dataset.kind === 'session') return item.dataset.id === String(state.selectedSession);
    return item.dataset.kind === 'folder'
      ? item.dataset.folder === state.selectedFolder
      : item.dataset.name === state.selected;
  }

  /** The selected item's row, or null when it isn't showing (in a closed folder, or not found by the search). */
  function selectedListItem() {
    return [...dom.workspaceList.children].find(isSelectedItem) ?? null;
  }

  /** Applies the selection to the existing items (no rebuild, so clicks aren't disturbed). */
  function updateSelection({ scroll = false } = {}) {
    let selectedItem = null;
    for (const item of dom.workspaceList.children) {
      const on = isSelectedItem(item);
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

  /** What is selected from now on: one of these, or nothing. The list shows it with `updateSelection`. */
  function setSelection({ workspace, folder, session } = {}) {
    state.selected = workspace ?? null;
    state.selectedFolder = folder ?? null;
    state.selectedSession = session ?? null;
  }

  function selectWorkspace(name, { scroll = false } = {}) {
    const changed = state.selected !== name;
    setSelection({ workspace: name });
    updateSelection({ scroll });
    if (changed) host.selectionChanged();
  }

  function selectFolder(path, { scroll = false } = {}) {
    const changed = state.selected !== null;
    setSelection({ folder: path });
    updateSelection({ scroll });
    if (changed) host.selectionChanged();
  }

  function selectSession(id, { scroll = false } = {}) {
    setSelection({ session: id });
    updateSelection({ scroll });
  }

  /** Select a sidebar item, whatever it is. */
  function selectItem(item, options) {
    if (item.dataset.kind === 'folder') selectFolder(item.dataset.folder, options);
    else if (item.dataset.kind === 'session') selectSession(Number(item.dataset.id), options);
    else selectWorkspace(item.dataset.name, options);
  }

  /** After saving or moving something: show the selected item (ending a search that hides it). */
  function revealSelection() {
    if (searching() && !selectedListItem()) setSearch('');
    updateSelection({ scroll: true });
  }

  // ---------------------------------------------------------------------------
  // Folders that are closed

  function loadCollapsed() {
    try {
      const list = JSON.parse(readStorage(STORAGE.collapsed) ?? '[]');
      return new Set(Array.isArray(list) ? list.filter((path) => typeof path === 'string') : []);
    } catch {
      return new Set();
    }
  }

  function saveCollapsed() {
    writeStorage(STORAGE.collapsed, JSON.stringify([...state.collapsed]));
  }

  /** Whether a folder shows closed. While searching, every folder starts open. */
  function isCollapsed(path) {
    return (searching() ? state.searchCollapsed : state.collapsed).has(path);
  }

  /** Open `path` and every folder above it, so it shows in the sidebar. */
  function expandTo(path) {
    let changed = false;
    const parts = String(path).split('/');
    for (let i = 1; i <= parts.length; i += 1) {
      const folder = parts.slice(0, i).join('/');
      if (state.collapsed.delete(folder)) changed = true;
      state.searchCollapsed.delete(folder);
    }
    if (changed) saveCollapsed();
  }

  /** After a folder is renamed or moved, keep its (and its subfolders') open/closed state. */
  function renameCollapsed(oldPath, newPath) {
    const next = new Set();
    for (const path of state.collapsed) {
      if (path === oldPath) {
        if (newPath) next.add(newPath);
      } else if (path.startsWith(`${oldPath}/`)) {
        const rest = path.slice(oldPath.length + 1);
        next.add(newPath ? `${newPath}/${rest}` : rest);
      } else {
        next.add(path);
      }
    }
    state.collapsed = next;
    saveCollapsed();
  }

  function toggleFolder(path, open = isCollapsed(path)) {
    // While searching, closing a folder lasts only until the search changes.
    const closed = searching() ? state.searchCollapsed : state.collapsed;
    if (open) closed.delete(path);
    else closed.add(path);
    if (!searching()) saveCollapsed();
    renderSidebar();
  }

  // ---------------------------------------------------------------------------
  // The search: it filters the tree and the recent folders as you type

  function searching() {
    return state.search.words.length > 0;
  }

  /** Every searched word is in one of `texts` (null ones are skipped). */
  function matchesSearch(...texts) {
    return matchesWords(state.search.words, ...texts);
  }

  /**
   * What the search looks at. A workspace's folder counts, so everything inside a matching
   * folder shows too, and "work api" finds api in work/. Its folder on disk counts by name only
   * ("bash-workspace"), not the whole path, or "d" would match everything on D:.
   */
  function workspaceMatches(ws) {
    return matchesSearch(ws.folder, ws.name, folderName(ws.dir));
  }

  function recentMatches(recent) {
    return matchesSearch(recent.name, folderName(recent.dir));
  }

  /** The tree rows that match the search, plus the folders they're in (for the path to them). */
  function searchRows(rows) {
    const matched = new Set();
    const parents = new Set();
    const addParents = (path) => {
      const parts = String(path).split('/');
      for (let i = 1; i <= parts.length; i += 1) parents.add(parts.slice(0, i).join('/'));
    };
    for (const row of rows) {
      if (row.kind === 'folder') {
        if (!matchesSearch(row.path)) continue;
        matched.add(row);
        addParents(row.path);
      } else {
        const ws = host.findWorkspace(row.name);
        if (!ws || !workspaceMatches(ws)) continue;
        matched.add(row);
        if (ws.folder) addParents(ws.folder);
      }
    }
    return rows.filter((row) => matched.has(row) || (row.kind === 'folder' && parents.has(row.path)));
  }

  /** A span showing `text`, with what the search matched in it marked. */
  function nameSpan(className, text) {
    return markedSpan(className, text, state.search.words);
  }

  /** Search for `text` (from the search box, or typed into the list). */
  function setSearch(text) {
    const value = String(text ?? '');
    if (dom.search.value !== value) dom.search.value = value;
    dom.searchClear.hidden = value === '';
    const words = searchWords(value);
    const same = words.join(' ') === state.search.words.join(' ');
    const wasSearching = searching();
    // Ending a search on an item it found: open the folders above that item, so it still shows.
    const revealSelected = wasSearching && words.length === 0 && selectedListItem() !== null;
    state.search = { text: value, words };
    if (same) return;
    state.searchCollapsed = new Set();
    if (revealSelected) {
      const above = state.selected !== null ? host.findWorkspace(state.selected)?.folder : findFolder(state.selectedFolder)?.parent;
      if (above) expandTo(above);
    }
    dom.sidebar.classList.toggle('searching', searching());
    renderSidebar();
    renderRecent();
    const selected = selectedListItem();
    if (selected) selected.scrollIntoView({ block: 'nearest' });
    else dom.workspaceList.scrollTop = 0;
  }

  /** To the search box (showing the sidebar if it's hidden). */
  function focusSearch({ selectAll = true } = {}) {
    host.showSidebar();
    dom.search.focus({ preventScroll: true });
    if (selectAll) {
      dom.search.select();
    } else {
      const end = dom.search.value.length;
      dom.search.setSelectionRange(end, end);
    }
  }

  /**
   * ↓ or Enter in the search box: to the first result. Enter also opens it (a workspace's Open menu),
   * and once something is opened from that menu the search is done, so it's cleared.
   */
  function goToFirstResult(open) {
    const items = [...dom.workspaceList.children];
    if (!searching()) {
      // Nothing to search for: just into the list, keeping its selection.
      if (!selectedListItem() && items[0]) selectItem(items[0], { scroll: true });
      dom.workspaceList.focus({ preventScroll: true });
      return;
    }
    const item = open ? (items.find((row) => row.dataset.kind === 'workspace') ?? items[0]) : items[0];
    if (item) {
      cancelPendingMenu();
      selectItem(item, { scroll: true });
      dom.workspaceList.focus({ preventScroll: true });
      const ws = open && item.dataset.kind === 'workspace' ? host.findWorkspace(item.dataset.name) : null;
      if (ws) {
        host.run(async () => {
          if (await host.openMenu(ws, item)) setSearch('');
        });
      }
      return;
    }
    // Nothing in the tree: the recent folders that match, if they're showing.
    const recent = dom.recentSection.hidden || state.recentHidden ? null : dom.recentList.firstElementChild;
    if (!recent) return;
    recent.focus();
    if (open) recent.click();
  }

  function onSearchKeyDown(event) {
    if (event.isComposing || event.ctrlKey || event.altKey || event.metaKey) return;
    switch (event.key) {
      case 'Escape':
        if (dom.search.value) setSearch('');
        else host.focusTerminal(); // or to the list, without a tab
        break;
      case 'ArrowDown':
        goToFirstResult(false);
        break;
      case 'Enter':
        goToFirstResult(true);
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  /** In the workspace list, typing a letter starts a search there; Backspace edits it and Esc ends it. */
  function typeToSearch(event) {
    if (event.isComposing) return false;
    if (event.key === 'Escape' && searching()) {
      setSearch('');
    } else if (event.key === 'Backspace' && dom.search.value) {
      setSearch(dom.search.value.slice(0, -1));
      focusSearch({ selectAll: false });
    } else if (/^\S$/u.test(event.key)) {
      setSearch(dom.search.value + event.key);
      focusSearch({ selectAll: false });
    } else {
      return false;
    }
    event.preventDefault();
    return true;
  }

  // ---------------------------------------------------------------------------
  // The tree

  /** `rows` (in tree order) minus the contents of closed folders. */
  function openRows(rows) {
    const open = [];
    let hiddenBelow = Infinity; // depth of a closed folder whose contents are being skipped
    for (const row of rows) {
      const depth = Number(row?.depth) || 0;
      if (depth > hiddenBelow) continue;
      hiddenBelow = Infinity;
      open.push(row);
      if (row.kind === 'folder' && isCollapsed(row.path)) hiddenBelow = depth;
    }
    return open;
  }

  function folderItem(folder, depth, index) {
    const open = !isCollapsed(folder.path);
    const item = el('li', open ? 'folder-item' : 'folder-item collapsed');
    item.id = `workspace-item-${index}`;
    item.dataset.kind = 'folder';
    item.dataset.folder = folder.path;
    item.draggable = true;
    item.setAttribute('role', 'treeitem');
    item.setAttribute('aria-level', String(depth + 1));
    item.setAttribute('aria-expanded', String(open));
    item.setAttribute('aria-selected', 'false');
    item.style.setProperty('--depth', String(depth));
    const hex = cssColor(folder.hex);
    if (hex) item.style.setProperty('--folder-color', hex);
    const count = folder.count === 1 ? '1 workspace' : `${folder.count} workspaces`;
    item.title = `${folder.path}\n${count}. Drag workspaces or folders onto it.`;

    const chevron = el('span', 'folder-chevron');
    const chevronSvg = icon('chevron', 'chevron-svg');
    if (chevronSvg) chevron.append(chevronSvg);
    const glyph = el('span', 'folder-icon');
    const svg = icon(open ? 'folderOpen' : 'folder', 'folder-svg');
    if (svg) glyph.append(svg);
    const more = el('button', 'ws-more icon-button', '⋯');
    more.type = 'button';
    more.tabIndex = -1;
    more.title = 'New workspace or folder here, edit or remove';
    const badge = el('span', 'tab-badge');
    item.append(chevron, glyph, nameSpan('folder-name', folder.name), badge, el('span', 'folder-count', folder.count || ''), more);
    return item;
  }

  function workspaceItem(ws, index, depth = 0) {
    const item = el('li', ws.exists === false ? 'workspace-item missing' : 'workspace-item');
    item.id = `workspace-item-${index}`;
    item.dataset.kind = 'workspace';
    item.dataset.name = ws.name;
    item.draggable = true;
    item.setAttribute('role', 'treeitem');
    item.setAttribute('aria-level', String(depth + 1));
    item.setAttribute('aria-selected', 'false');
    item.style.setProperty('--depth', String(depth));
    const hex = cssColor(ws.hex);
    if (hex) item.style.setProperty('--ws-color', hex);
    item.title = ws.exists === false ? `${ws.dir}\nThis folder doesn't exist anymore.` : ws.dir;

    const more = el('button', 'ws-more icon-button', '⋯');
    more.type = 'button';
    more.tabIndex = -1;
    more.title = 'Edit or remove';

    item.append(el('span', 'ws-icon', ws.symbol || ''), nameSpan('ws-name', ws.name));
    if (ws.hasLayout) {
      const mark = el('span', 'ws-layout');
      mark.title = `Saved layout: ${host.layoutText(ws)}. Double-click to open it.`;
      const svg = icon('layout', 'ws-layout-icon');
      if (svg) mark.append(svg);
      item.append(mark);
    }
    item.append(el('span', 'tab-badge'), el('span', 'ws-used', ws.used || ''), more);
    return item;
  }

  function renderSidebar() {
    const workspaces = host.overview()?.workspaces ?? [];
    // Without a tree (shouldn't happen), the plain recent list.
    const tree = host.overview()?.tree?.length
      ? host.overview().tree
      : workspaces.map((ws) => ({ kind: 'workspace', name: ws.name, depth: 0 }));
    const found = searching() ? searchRows(tree) : tree;
    const rows = openRows(found);

    if (searching()) {
      const matches = found.filter((row) => row.kind === 'workspace').length;
      dom.wsCount.textContent = `${matches}/${workspaces.length}`;
      dom.wsCount.title = `${matches} of ${workspaces.length} workspaces match the search`;
    } else {
      dom.wsCount.textContent = String(workspaces.length);
      dom.wsCount.title = '';
    }
    dom.searchEmpty.hidden = !searching() || found.length > 0;
    if (!dom.searchEmpty.hidden) {
      dom.searchEmpty.textContent = `No workspace or folder matches “${state.search.text.trim()}”.`;
    }

    const items = [];
    for (const row of rows) {
      const depth = Number(row.depth) || 0;
      if (row.kind === 'folder') {
        const folder = findFolder(row.path);
        if (folder) items.push(folderItem(folder, depth, items.length));
      } else {
        const ws = host.findWorkspace(row.name);
        if (ws) items.push(workspaceItem(ws, items.length, depth));
      }
    }
    dom.workspaceList.replaceChildren(...items);
    placeSessionRows();
    updateSelection();
    paintSidebarBadges(host.clock());
  }

  /** Only the "used" times changed: update them without rebuilding the list. */
  function updateUsedTimes() {
    for (const item of dom.workspaceList.children) {
      if (item.dataset.kind !== 'workspace') continue;
      const ws = host.findWorkspace(item.dataset.name);
      const span = item.querySelector('.ws-used');
      const used = ws?.used || '';
      if (span && span.textContent !== used) span.textContent = used;
    }
  }

  /** The dot on a workspace with a waiting tab, and on a closed folder for what is inside. In place, as in the tab bar. */
  function paintSidebarBadges(time) {
    const names = new Set(host.waitingTabs(time).map((tab) => tab.target.workspace));
    const workspaces = (host.overview()?.workspaces ?? []).filter((ws) => names.has(ws.name));
    const waitsIn = (folder) => workspaces.some((ws) => `${ws.folder ?? ''}/`.startsWith(`${folder}/`));
    for (const item of dom.workspaceList.children) {
      const { kind, name, folder } = item.dataset;
      if (kind === 'session') continue;
      // With its tabs listed under it, the dot is on the one that waits.
      const dot = kind === 'folder' ? isCollapsed(folder) && waitsIn(folder) : searching() && names.has(name);
      host.paintDot(item.querySelector('.tab-badge'), dot);
    }
    for (const tab of host.tabs()) {
      const row = state.sessionRows.get(tab.tabId);
      if (row) host.paintBadge(row, tab, time);
    }
  }

  // ---------------------------------------------------------------------------
  // The open tabs, each as a row under its workspace (or under its recent folder): what runs there and how it stands,
  // one click away. Not while searching: that list is what the search found.

  function sessionRow(tab) {
    const row = el('li', 'session-item');
    row.id = `session-item-${tab.tabId}`;
    row.dataset.kind = 'session';
    row.dataset.id = String(tab.tabId);
    row.setAttribute('role', 'treeitem');
    row.setAttribute('aria-selected', 'false');
    const panes = el('span', 'session-panes');
    const close = el('button', 'session-close icon-button', '×');
    close.type = 'button';
    close.tabIndex = -1;
    close.title = 'Close';
    row.append(el('span', 'tab-badge'), el('span', 'session-name'), panes, close);
    return row;
  }

  /** The open tabs that belong under a sidebar row. */
  function tabsUnder(row) {
    const { kind, name, dir } = row.dataset;
    if (kind === 'workspace') return host.tabs().filter((tab) => tab.target.workspace === name);
    if (dir) return host.tabs().filter((tab) => !tab.target.workspace && host.samePath(tab.target.dir) === host.samePath(dir));
    return [];
  }

  /** Puts the rows of the open tabs where they belong. A row that stays isn't replaced, so no click gets lost. */
  function placeSessionRows() {
    const open = new Set(host.tabs().map((tab) => tab.tabId));
    for (const id of state.sessionRows.keys()) if (!open.has(id)) state.sessionRows.delete(id);
    for (const list of [dom.workspaceList, dom.recentList]) {
      const rows = [];
      for (const row of list.children) {
        if (row.dataset.kind === 'session') continue;
        rows.push(row);
        if (searching()) continue;
        const depth = Number(row.style.getPropertyValue('--depth')) || 0;
        for (const tab of tabsUnder(row)) {
          const session = state.sessionRows.get(tab.tabId) ?? sessionRow(tab);
          state.sessionRows.set(tab.tabId, session);
          session.dataset.workspace = tab.target.workspace ?? '';
          session.style.setProperty('--depth', String(depth));
          session.setAttribute('aria-level', String(depth + 2));
          if (tab.target.hex) session.style.setProperty('--ws-color', tab.target.hex);
          else session.style.removeProperty('--ws-color');
          if (list === dom.recentList) session.tabIndex = 0;
          else session.removeAttribute('tabindex');
          rows.push(session);
          paintSessionRow(tab);
        }
      }
      const stays = new Set(rows);
      for (const node of [...list.children]) if (!stays.has(node)) node.remove();
      rows.forEach((node, at) => {
        if (list.children[at] !== node) list.insertBefore(node, list.children[at] ?? null);
      });
    }
  }

  /** The row's text, tooltip and whether its tab is the one in front, in place. */
  function paintSessionRow(tab) {
    const row = state.sessionRows.get(tab.tabId);
    if (!row) return;
    const { name, tooltip } = host.tabText(tab);
    setText(row.querySelector('.session-name'), name);
    setText(row.querySelector('.session-panes'), tab.panes.length > 1 ? `${tab.panes.length} panes` : '');
    setTip(row, tooltip);
    if (tab === host.activeTab()) row.setAttribute('aria-current', 'true');
    else row.removeAttribute('aria-current');
  }

  /** A click on an open tab's row goes to it; its × closes it. True when that's what was clicked. */
  function onSessionRowClick(event) {
    const row = event.target.closest('.session-item');
    if (!row) return false;
    cancelPendingMenu();
    const tab = tabOf(row);
    if (tab && event.target.closest('.session-close')) host.run(() => host.closeTab(tab));
    else if (tab) {
      selectSession(tab.tabId); // where the arrow keys go on from
      host.showTab(tab);
    }
    return true;
  }

  /** A middle click on an open tab's row closes it, as in the tab bar. */
  function onSessionRowAuxClick(event) {
    if (event.button !== 1) return;
    const row = event.target.closest('.session-item');
    const tab = row ? tabOf(row) : null;
    if (!tab) return;
    event.preventDefault();
    host.run(() => host.closeTab(tab));
  }

  function onSessionRowMenu(event) {
    const row = event.target.closest('.session-item');
    if (!row) return false;
    event.preventDefault();
    const tab = tabOf(row);
    if (tab) host.run(() => host.tabMenu(tab, { x: event.clientX, y: event.clientY }));
    return true;
  }

  // ---------------------------------------------------------------------------
  // The mouse and the keys in the tree

  function cancelPendingMenu() {
    clearTimeout(state.clickTimer);
    state.clickTimer = 0;
  }

  function onWorkspaceClick(event) {
    if (onSessionRowClick(event)) return;
    const folderRow = event.target.closest('.folder-item');
    if (folderRow && dom.workspaceList.contains(folderRow)) {
      const path = folderRow.dataset.folder;
      cancelPendingMenu();
      selectFolder(path);
      const more = event.target.closest('.ws-more');
      if (more) host.run(() => manageFolder(path, more));
      else toggleFolder(path);
      return;
    }
    const item = event.target.closest('.workspace-item');
    if (!item || !dom.workspaceList.contains(item)) return;
    const name = item.dataset.name;
    cancelPendingMenu();
    selectWorkspace(name);

    const more = event.target.closest('.ws-more');
    if (more) {
      host.run(() => manageWorkspace(name, more));
      return;
    }
    if (event.detail === 2) {
      // Double-click: open it right away, as its saved layout or a shell
      // (the Open menu of the first click never opened).
      host.run(() => host.openWorkspace(name));
      return;
    }
    if (event.detail > 2) return;
    // Wait briefly for a second click before opening the Open menu, so a
    // double-click doesn't open a menu over the item it is aimed at.
    state.clickTimer = setTimeout(() => {
      state.clickTimer = 0;
      if (isDialogOpen()) return;
      const current = workspaceItemByName(name);
      const ws = host.findWorkspace(name);
      if (current && ws) host.run(() => host.openMenu(ws, current));
    }, DOUBLE_CLICK_MS);
  }

  function onWorkspaceMouseDown(event) {
    // Closing a tab or going to one from its row: the keyboard isn't meant for the list.
    if (event.target.closest('.session-item')) {
      event.preventDefault();
      return;
    }
    // The ⋯ button shouldn't take focus; keep it on the list for ↑/↓/F2/Delete.
    if (event.target.closest('.ws-more')) {
      event.preventDefault();
      dom.workspaceList.focus({ preventScroll: true });
    }
  }

  function onWorkspaceContextMenu(event) {
    event.preventDefault();
    cancelPendingMenu();
    if (onSessionRowMenu(event)) return;
    const folderRow = event.target.closest('.folder-item');
    if (folderRow && dom.workspaceList.contains(folderRow)) {
      const path = folderRow.dataset.folder;
      selectFolder(path);
      host.run(() => manageFolder(path, { x: event.clientX, y: event.clientY }));
      return;
    }
    // Right-click on empty space: make something.
    if (event.target === dom.workspaceList && event.button === 2) {
      const at = { x: event.clientX, y: event.clientY };
      host.run(async () => {
        const choice = await showMenu({
          anchor: at,
          title: 'Workspaces',
          items: [
            { label: 'New workspace…', value: 'workspace', keys: action('new-workspace').keys },
            { label: 'New folder…', value: 'folder' },
            { label: 'Open a folder…', value: 'open', keys: action('open-folder').keys, separatorBefore: true },
          ],
        });
        if (choice === 'workspace') await newWorkspace({ folder: null });
        else if (choice === 'folder') await newFolder(null);
        else if (choice === 'open') await host.openFolder(at);
      });
      return;
    }
    const item = event.target.closest('.workspace-item');
    if (item && dom.workspaceList.contains(item)) {
      const name = item.dataset.name;
      selectWorkspace(name);
      host.run(() => manageWorkspace(name, { x: event.clientX, y: event.clientY }));
      return;
    }
    // Menu key or Shift+F10 on the list: the selected item.
    if (state.selectedSession !== null) {
      const row = selectedListItem();
      const tab = row ? tabOf(row) : null;
      if (tab) host.run(() => host.tabMenu(tab, row));
      return;
    }
    if (state.selectedFolder !== null) {
      const path = state.selectedFolder;
      const row = folderItemByPath(path);
      if (row) host.run(() => manageFolder(path, row));
      return;
    }
    const selected = state.selected !== null ? workspaceItemByName(state.selected) : null;
    if (selected) {
      const name = state.selected;
      host.run(() => manageWorkspace(name, selected));
    }
  }

  function onWorkspaceKeyDown(event) {
    if (event.target !== dom.workspaceList) return;
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    if (typeToSearch(event)) return;
    const items = [...dom.workspaceList.children];
    if (!items.length) return;
    const index = items.findIndex(isSelectedItem);
    const current = index >= 0 ? items[index] : null;
    const last = items.length - 1;
    const select = (i) => selectItem(items[i], { scroll: true });
    const depthOf = (item) => Number(item.style.getPropertyValue('--depth')) || 0;
    const isFolder = current?.dataset.kind === 'folder';
    const session = current?.dataset.kind === 'session' ? tabOf(current) : null;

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
      case 'ArrowRight':
        if (current?.dataset.kind === 'workspace' && items[index + 1]?.dataset.kind === 'session') {
          select(index + 1);
          break;
        }
        if (!isFolder) return;
        if (isCollapsed(current.dataset.folder)) toggleFolder(current.dataset.folder, true);
        else if (items[index + 1] && depthOf(items[index + 1]) > depthOf(current)) select(index + 1);
        break;
      case 'ArrowLeft': {
        if (!current) return;
        if (session) {
          selectWorkspace(current.dataset.workspace, { scroll: true });
          break;
        }
        if (isFolder && !isCollapsed(current.dataset.folder)) {
          toggleFolder(current.dataset.folder, false);
          break;
        }
        // Up to the folder it's in.
        const parent = isFolder ? findFolder(current.dataset.folder)?.parent : host.findWorkspace(current.dataset.name)?.folder;
        if (parent) selectFolder(parent, { scroll: true });
        break;
      }
      case 'Enter':
      case ' ':
        if (!current) return;
        if (session) {
          host.showTab(session);
        } else if (isFolder) {
          toggleFolder(current.dataset.folder);
        } else if (event.key === 'Enter') {
          cancelPendingMenu();
          const ws = host.findWorkspace(current.dataset.name);
          if (ws) host.run(() => host.openMenu(ws, current));
        } else {
          return;
        }
        break;
      case 'F2':
        if (!current) return;
        if (session) {
          host.renameTab(session);
        } else if (isFolder) host.run(() => editFolder(current.dataset.folder));
        else host.run(() => editWorkspace(current.dataset.name));
        break;
      case 'Delete':
        if (!current) return;
        if (session) host.run(() => host.closeTab(session));
        else if (isFolder) host.run(() => removeFolder(current.dataset.folder));
        else host.run(() => removeWorkspace(current.dataset.name));
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  // ---------------------------------------------------------------------------
  // Dragging workspaces and folders onto folders (or onto empty space: the top level)

  function onDragStart(event) {
    const item = event.target.closest?.('.workspace-item, .folder-item');
    if (!item || !dom.workspaceList.contains(item)) return;
    cancelPendingMenu();
    state.drag =
      item.dataset.kind === 'folder'
        ? { kind: 'folder', path: item.dataset.folder }
        : { kind: 'workspace', name: item.dataset.name };
    event.dataTransfer.effectAllowed = 'move';
    event.dataTransfer.setData('text/plain', item.dataset.folder ?? item.dataset.name ?? '');
    item.classList.add('dragging');
  }

  /** Where a drop at `event` would put what's dragged: { folder, mark }, or null if it can't go there. */
  function dropTarget(event) {
    const drag = state.drag;
    if (!drag) return null;
    const folderRow = event.target.closest?.('.folder-item');
    // An open tab's row counts as its workspace.
    const wsName = event.target.closest?.('.workspace-item')?.dataset.name ?? event.target.closest?.('.session-item')?.dataset.workspace;
    let folder = null;
    let mark = dom.workspaceList;
    if (folderRow) {
      folder = folderRow.dataset.folder;
      mark = folderRow;
    } else if (wsName) {
      // Onto a workspace: next to it, in its folder.
      folder = host.findWorkspace(wsName)?.folder ?? null;
      mark = folder ? (folderItemByPath(folder) ?? dom.workspaceList) : dom.workspaceList;
    }
    if (drag.kind === 'workspace') {
      const ws = host.findWorkspace(drag.name);
      if (!ws || (ws.folder ?? null) === folder) return null;
    } else {
      const source = findFolder(drag.path);
      if (!source) return null;
      if (folder !== null && (folder === drag.path || folder.startsWith(`${drag.path}/`))) return null;
      if ((source.parent ?? null) === folder) return null;
    }
    return { folder, mark };
  }

  function clearDropMarks() {
    for (const node of dom.workspaceList.querySelectorAll('.drop-target')) node.classList.remove('drop-target');
    dom.workspaceList.classList.remove('drop-top');
  }

  function onDragOver(event) {
    const target = dropTarget(event);
    clearDropMarks();
    if (!target) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'move';
    if (target.mark === dom.workspaceList) dom.workspaceList.classList.add('drop-top');
    else target.mark.classList.add('drop-target');
  }

  function onDrop(event) {
    const target = dropTarget(event);
    const drag = state.drag;
    clearDropMarks();
    if (!target || !drag) return;
    event.preventDefault();
    host.run(() => moveInto(drag, target.folder));
  }

  function onDragEnd() {
    clearDropMarks();
    for (const node of dom.workspaceList.querySelectorAll('.dragging')) node.classList.remove('dragging');
    state.drag = null;
  }

  /** Move a workspace or a folder into `folder` (null: the top level), from a drag in the sidebar. */
  async function moveInto(drag, folder) {
    if (drag.kind === 'workspace') {
      const ws = host.findWorkspace(drag.name);
      if (!ws || (ws.folder ?? null) === folder) return;
      await api.moveWorkspace(drag.name, folder);
      if (folder) expandTo(folder);
      setSelection({ workspace: drag.name });
      await host.refreshOverview();
      revealSelection();
      host.message(folder ? `Moved ${drag.name} to ${folder}.` : `Moved ${drag.name} to the top level.`, 'good');
      return;
    }
    const source = findFolder(drag.path);
    if (!source) return;
    const path = folder ? `${folder}/${source.name}` : source.name;
    if (path === source.path) return;
    const saved = await api.saveFolder({ original: source.path, path, color: source.color ?? null });
    renameCollapsed(source.path, saved);
    if (folder) expandTo(folder);
    setSelection({ folder: saved });
    await host.refreshOverview();
    revealSelection();
    host.message(`Moved folder ${source.path} to ${saved}.`, 'good');
  }

  // ---------------------------------------------------------------------------
  // Making and changing workspaces

  /** ⋯ / right-click on a workspace: Open…, Edit…, Remove…. */
  async function manageWorkspace(name, anchor) {
    const ws = host.findWorkspace(name);
    if (!ws) return;
    const choice = await showMenu({
      anchor,
      title: ws.name,
      subtitle: ws.dir,
      items: [
        { label: 'Open…', value: 'open', keys: 'Enter' },
        { label: 'Edit…', value: 'edit', keys: 'F2' },
        { label: 'Remove…', value: 'remove', keys: 'Del', danger: true, separatorBefore: true },
      ],
    });
    if (choice === 'open') {
      const current = host.findWorkspace(name);
      if (current) await host.openMenu(current, workspaceItemByName(name) ?? anchor);
    } else if (choice === 'edit') {
      await editWorkspace(name);
    } else if (choice === 'remove') {
      await removeWorkspace(name);
    }
  }

  function folderPicker(overview) {
    return (start) => api.pickFolder(start || overview.startDir || null);
  }

  /**
   * The new-workspace form. `folder`: the sidebar folder to put it in (default: the selected
   * folder); `dir` / `name`: what to fill in (default: the active tab's folder, no name).
   * Resolves to the saved name, or null.
   */
  async function newWorkspace({ folder, dir, name } = {}) {
    const overview = await host.ensureOverview();
    const defaultDir = dir ?? host.activeTab()?.target.dir ?? overview.startDir ?? '';
    let savedName = null;
    let savedFolder = null;
    const saved = await workspaceDialog({
      overview,
      existing: null,
      defaultDir,
      defaultName: name ?? '',
      defaultFolder: folder !== undefined ? folder : state.selectedFolder,
      pickFolder: folderPicker(overview),
      checkCommands: api.checkCommands,
      save: async (values) => {
        // Rejects with the backend's error string, which the dialog shows.
        await api.saveWorkspace({ ...values, original: null });
        savedName = String(values.name).trim();
        savedFolder = values.folder ?? null;
      },
    });
    if (!saved || !savedName) return null;
    if (savedFolder) expandTo(savedFolder);
    setSelection({ workspace: savedName });
    await host.refreshOverview();
    revealSelection();
    host.selectionChanged();
    host.message(`Saved workspace ${savedName}. Click it to open a shell or a CLI there.`, 'good');
    return savedName;
  }

  /** Save a folder opened without a workspace (a tab or a recent folder) as a workspace. */
  async function saveFolderAsWorkspace(dir) {
    const name = await newWorkspace({ dir, name: suggestWorkspaceName(dir), folder: state.selectedFolder });
    if (!name) return;
    host.adoptTabs(dir, name);
    try {
      await api.forgetDir(dir);
      await host.refreshOverview();
    } catch (err) {
      console.warn('forget recent folder', err);
    }
  }

  async function editWorkspace(name) {
    const overview = await host.ensureOverview();
    const existing = host.findWorkspace(name);
    if (!existing) return;
    let savedName = null;
    let renamed = [];
    const saved = await workspaceDialog({
      overview,
      existing,
      defaultDir: existing.dir,
      pickFolder: folderPicker(overview),
      checkCommands: api.checkCommands,
      save: async (values) => {
        await api.saveWorkspace({ ...values, original: existing.name });
        savedName = String(values.name).trim();
        renamed = values.renamedCommands;
      },
    });
    if (!saved || !savedName) return;
    host.renameWorkspace(name, savedName, renamed);
    await host.refreshOverview();
    const moved = host.findWorkspace(savedName)?.folder;
    if (moved) expandTo(moved);
    setSelection({ workspace: savedName });
    await host.refreshOverview();
    host.renderTabs();
    revealSelection();
    host.selectionChanged();
    host.message(`Saved workspace ${savedName}.`, 'good');
  }

  async function removeWorkspace(name) {
    const ok = await confirmDialog({
      title: 'Remove workspace',
      message: `Remove workspace ${name}? The folder itself is not touched.`,
      confirmLabel: 'Remove',
      danger: true,
    });
    if (!ok) return;
    const before = host.overview()?.workspaces ?? [];
    const index = before.findIndex((ws) => ws.name === name);
    try {
      await api.removeWorkspace(name);
    } catch (err) {
      host.message(`Couldn't remove ${name}: ${errorText(err)}`, 'bad');
      return;
    }
    if (state.selected === name) {
      const neighbor = before[index + 1] ?? before[index - 1] ?? null;
      setSelection({ workspace: neighbor?.name });
    }
    await host.refreshOverview();
    updateSelection({ scroll: true });
    host.selectionChanged();
    host.message(`Removed workspace ${name}. The folder itself was not touched.`, 'good');
  }

  // ---------------------------------------------------------------------------
  // Making and changing folders (they only group workspaces; nothing on disk changes)

  /** ⋯ / right-click on a folder. */
  async function manageFolder(path, anchor) {
    const folder = findFolder(path);
    if (!folder) return;
    const open = !isCollapsed(path);
    const choice = await showMenu({
      anchor,
      title: folder.name,
      subtitle: folder.count === 1 ? '1 workspace' : `${folder.count} workspaces`,
      items: [
        { label: 'New workspace here…', value: 'new-workspace' },
        { label: 'New folder inside…', value: 'new-folder' },
        { label: open ? 'Collapse' : 'Expand', value: 'toggle', detail: open ? '←' : '→', separatorBefore: true },
        { label: 'Edit…', value: 'edit', keys: 'F2' },
        { label: 'Remove…', value: 'remove', keys: 'Del', danger: true, separatorBefore: true },
      ],
    });
    if (choice === 'new-workspace') await newWorkspace({ folder: path });
    else if (choice === 'new-folder') await newFolder(path);
    else if (choice === 'toggle') toggleFolder(path);
    else if (choice === 'edit') await editFolder(path);
    else if (choice === 'remove') await removeFolder(path);
  }

  /** The new-folder form; `parent` is where it goes (default: the selected folder). */
  async function newFolder(parent = state.selectedFolder) {
    const overview = await host.ensureOverview();
    let savedPath = null;
    const saved = await folderDialog({
      overview,
      existing: null,
      parent,
      save: async (values) => {
        savedPath = await api.saveFolder({ ...values, original: null });
      },
    });
    if (!saved || !savedPath) return;
    expandTo(savedPath);
    setSelection({ folder: savedPath });
    await host.refreshOverview();
    revealSelection();
    host.message(`Created folder ${savedPath}. Drag workspaces onto it, or right-click it for New workspace here.`, 'good');
  }

  async function editFolder(path) {
    const overview = await host.ensureOverview();
    const existing = findFolder(path);
    if (!existing) return;
    let savedPath = null;
    const saved = await folderDialog({
      overview,
      existing,
      save: async (values) => {
        savedPath = await api.saveFolder(values);
      },
    });
    if (!saved || !savedPath) return;
    if (savedPath !== path) renameCollapsed(path, savedPath);
    const parent = savedPath.includes('/') ? savedPath.slice(0, savedPath.lastIndexOf('/')) : null;
    if (parent) expandTo(parent);
    setSelection({ folder: savedPath });
    await host.refreshOverview();
    revealSelection();
    host.message(savedPath === path ? `Saved folder ${path}.` : `Moved folder ${path} to ${savedPath}.`, 'good');
  }

  async function removeFolder(path) {
    const folder = findFolder(path);
    if (!folder) return;
    const inside = host.overview().folders.filter((other) => other.parent === path).length;
    const direct = host.overview().workspaces.filter((ws) => ws.folder === path).length;
    const parts = [];
    if (direct) parts.push(direct === 1 ? '1 workspace' : `${direct} workspaces`);
    if (inside) parts.push(inside === 1 ? '1 folder' : `${inside} folders`);
    const into = folder.parent ? `folder ${folder.parent}` : 'the top level';
    const ok = await confirmDialog({
      title: 'Remove folder',
      message: parts.length
        ? `Remove folder ${path}? Its ${parts.join(' and ')} move up to ${into}. No workspace is removed.`
        : `Remove folder ${path}? It's empty.`,
      confirmLabel: 'Remove',
      danger: true,
    });
    if (!ok) return;
    try {
      await api.removeFolder(path);
    } catch (err) {
      host.message(`Couldn't remove folder ${path}: ${errorText(err)}`, 'bad');
      return;
    }
    renameCollapsed(path, folder.parent ?? '');
    if (state.selectedFolder === path) setSelection({ folder: folder.parent });
    await host.refreshOverview();
    updateSelection({ scroll: true });
    host.message(parts.length ? `Removed folder ${path}. What was in it moved to ${into}.` : `Removed folder ${path}.`, 'good');
  }

  // ---------------------------------------------------------------------------
  // Recent folders: opened without being saved as a workspace

  function recentItem(recent) {
    const item = el('li', recent.exists === false ? 'recent-item missing' : 'recent-item');
    item.dataset.dir = recent.dir;
    item.tabIndex = 0;
    item.title = recent.exists === false ? `${recent.dir}\nThis folder doesn't exist anymore.` : recent.dir;
    const glyph = el('span', 'recent-icon');
    const svg = icon('folder', 'folder-svg');
    if (svg) glyph.append(svg);
    const more = el('button', 'ws-more icon-button', '⋯');
    more.type = 'button';
    more.tabIndex = -1;
    more.title = 'Open, save as a workspace, or remove from this list';
    item.append(glyph, nameSpan('recent-name', recent.name || recent.dir), el('span', 'ws-used', recent.used || ''), more);
    return item;
  }

  function renderRecent() {
    const all = host.overview()?.recentDirs ?? [];
    // A search looks through all of them, not only the few shown without one.
    const recent = searching() ? all.filter(recentMatches) : all.slice(0, RECENT_SHOWN);
    dom.recentSection.hidden = recent.length === 0;
    dom.recentSection.classList.toggle('closed', state.recentHidden);
    dom.recentToggle.setAttribute('aria-expanded', String(!state.recentHidden));
    const key = JSON.stringify([state.search.words, recent]);
    if (key === state.recentKey) return;
    state.recentKey = key;
    dom.recentList.replaceChildren(...recent.map(recentItem));
    placeSessionRows();
  }

  function toggleRecent() {
    state.recentHidden = !state.recentHidden;
    writeStorage(STORAGE.recentHidden, String(state.recentHidden));
    renderRecent();
  }

  async function manageRecent(dir, anchor) {
    const recent = host.overview()?.recentDirs.find((r) => r.dir === dir);
    if (!recent) return;
    const choice = await showMenu({
      anchor,
      title: recent.name || dir,
      subtitle: dir,
      items: [
        { label: 'Open…', value: 'open', disabled: recent.exists === false },
        { label: 'Save as workspace…', value: 'save', disabled: recent.exists === false },
        { label: 'Remove from this list', value: 'forget', separatorBefore: true },
      ],
    });
    if (choice === 'open') await host.openFolderMenu(dir, anchor);
    else if (choice === 'save') await saveFolderAsWorkspace(dir);
    else if (choice === 'forget') {
      await api.forgetDir(dir);
      await host.refreshOverview();
    }
  }

  /** The Open menu for a recent folder, or why there is none. */
  async function openRecent(dir, anchor) {
    const recent = host.overview()?.recentDirs.find((r) => r.dir === dir);
    if (recent?.exists === false) host.message(`${dir} doesn't exist anymore.`, 'warn');
    else await host.openFolderMenu(dir, anchor);
  }

  function onRecentClick(event) {
    if (onSessionRowClick(event)) return;
    const item = event.target.closest('.recent-item');
    if (!item) return;
    const dir = item.dataset.dir;
    const more = event.target.closest('.ws-more');
    if (more) {
      host.run(() => manageRecent(dir, more));
      return;
    }
    host.run(() => openRecent(dir, item));
  }

  function onRecentKeyDown(event) {
    const item = event.target.closest('.recent-item, .session-item');
    if (!item || event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key === 'Enter') {
      event.preventDefault();
      item.click();
    } else if (event.key === 'Delete' && item.dataset.kind === 'session') {
      event.preventDefault();
      const tab = tabOf(item);
      if (tab) host.run(() => host.closeTab(tab));
    } else if (event.key === 'Delete') {
      event.preventDefault();
      host.run(async () => {
        await api.forgetDir(item.dataset.dir);
        await host.refreshOverview();
      });
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const next = event.key === 'ArrowDown' ? item.nextElementSibling : item.previousElementSibling;
      next?.focus();
    }
  }

  function onRecentContextMenu(event) {
    if (onSessionRowMenu(event)) return;
    const item = event.target.closest('.recent-item');
    if (!item) return;
    event.preventDefault();
    host.run(() => manageRecent(item.dataset.dir, { x: event.clientX, y: event.clientY }));
  }

  // ---------------------------------------------------------------------------
  // What app.js asks for

  /** The overview is a new one: show what is different. */
  function update() {
    const overview = host.overview();
    if (state.selected !== null && !host.findWorkspace(state.selected)) setSelection();
    if (state.selectedFolder !== null && !findFolder(state.selectedFolder)) setSelection();
    // Forget closed folders that are gone, so the list doesn't grow forever.
    const known = new Set(overview.folders.map((folder) => folder.path));
    if ([...state.collapsed].some((path) => !known.has(path))) {
      state.collapsed = new Set([...state.collapsed].filter((path) => known.has(path)));
      saveCollapsed();
    }
    // Rebuilding the list under the mouse can swallow a click, so only rebuild it
    // when something other than the "used" times changed.
    const key = JSON.stringify({
      workspaces: overview.workspaces.map(({ used: _used, ...rest }) => rest),
      folders: overview.folders,
      tree: overview.tree,
    });
    renderRecent();
    if (key !== state.listKey) {
      state.listKey = key;
      renderSidebar();
    } else {
      updateUsedTimes();
      updateSelection();
    }
  }

  /** Start on the most recently used workspace, unless it isn't showing: it may be in a closed folder. */
  function selectFirst() {
    const name = host.overview()?.workspaces[0]?.name;
    if (state.selected !== null || !name || !workspaceItemByName(name)) return;
    setSelection({ workspace: name });
    updateSelection();
  }

  /** From now on it answers to the mouse and the keys. */
  function listen() {
    dom.newWorkspace.addEventListener('click', () => host.run(() => newWorkspace()));
    dom.newFolder.addEventListener('click', () => host.run(() => newFolder()));
    dom.openFolder.addEventListener('click', () => host.run(() => host.openFolder(dom.openFolder)));

    dom.search.addEventListener('input', () => setSearch(dom.search.value));
    dom.search.addEventListener('keydown', onSearchKeyDown);
    // The clear button keeps the focus in the search box.
    dom.searchClear.addEventListener('mousedown', (event) => event.preventDefault());
    dom.searchClear.addEventListener('click', () => {
      setSearch('');
      dom.search.focus({ preventScroll: true });
    });

    dom.workspaceList.addEventListener('click', onWorkspaceClick);
    dom.workspaceList.addEventListener('auxclick', onSessionRowAuxClick);
    dom.workspaceList.addEventListener('mousedown', onWorkspaceMouseDown);
    dom.workspaceList.addEventListener('contextmenu', onWorkspaceContextMenu);
    dom.workspaceList.addEventListener('keydown', onWorkspaceKeyDown);
    dom.workspaceList.addEventListener('dragstart', onDragStart);
    dom.workspaceList.addEventListener('dragover', onDragOver);
    dom.workspaceList.addEventListener('dragleave', (event) => {
      if (!dom.workspaceList.contains(event.relatedTarget)) clearDropMarks();
    });
    dom.workspaceList.addEventListener('drop', onDrop);
    dom.workspaceList.addEventListener('dragend', onDragEnd);

    dom.recentToggle.addEventListener('click', toggleRecent);
    dom.recentList.addEventListener('click', onRecentClick);
    dom.recentList.addEventListener('auxclick', onSessionRowAuxClick);
    dom.recentList.addEventListener('keydown', onRecentKeyDown);
    dom.recentList.addEventListener('contextmenu', onRecentContextMenu);
  }

  for (const [node, name, className = 'button-svg'] of [
    [dom.newWorkspace, 'plus'],
    [dom.sidebarSearch, 'search', 'search-svg'],
    [dom.newFolder, 'folderPlus'],
    [dom.openFolder, 'folderOpen'],
    [dom.recentToggle.querySelector('.recent-chevron'), 'chevron'],
  ]) {
    node.prepend(icon(name, className));
  }
  dom.newWorkspace.append(keyCaps(action('new-workspace').keys));

  return {
    update,
    selectFirst,
    listen,
    focus: () => dom.workspaceList.focus({ preventScroll: true }),
    focusSearch,
    isSearchBox: (node) => node === dom.search,
    /** Name of the chosen workspace, or null. */
    selectedWorkspace: () => state.selected,

    /** The open tabs are others, or another one is in front. */
    placeTabs() {
      placeSessionRows();
      updateSelection();
    },
    paintTab: paintSessionRow,
    paintBadges: paintSidebarBadges,
    /** `tab` is in front now: it is the chosen one, if an open tab was. */
    tabShown(tab) {
      if (state.selectedSession !== null) setSelection({ session: tab.tabId });
    },
    /** `tab` is gone. If it was chosen, its workspace is instead. */
    tabClosed(tab) {
      if (state.selectedSession === tab.tabId) selectWorkspace(tab.target.workspace);
    },

    newWorkspace,
    newFolder,
    saveFolderAsWorkspace,
    openRecent,
  };
}
