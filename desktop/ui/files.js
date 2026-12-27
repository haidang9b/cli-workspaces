// The Files view: the active tab's directory as a tree, with the documents
// opened from it. It keeps up with what happens on disk by looking again every
// few seconds while it shows.
//
// Hard rules (CLAUDE.md): it never writes to a session, and a file changes only
// because the user typed, dropped or clicked something. Names and contents are
// untrusted text.

import { confirmDialog, showMenu } from './dialogs.js';
import { askFocus } from './focus.js';
import { Documents, recall, remember } from './documents.js';
import { icon } from './icons.js';
import { button, el, errorText, iconButton, plural, steady } from './parts.js';

const FIND_DELAY = 120; // ms after the last key, for names
const SEARCH_DELAY = 400; // the same for text, which takes longer
const SEARCH_FROM = 3; // characters before it searches by itself
const MAX_DROP = 25 * 1024 * 1024;
const COPYING_MS = 60 * 60 * 1000; // longer than any copy takes
const DRAG_TYPE = 'application/x-cliws-file';
const MARKS = {
  new: ['U', 'New, not tracked by git yet'],
  modified: ['M', 'Modified'],
  staged: ['S', 'Staged'],
  conflicted: ['!', 'Has conflicts'],
};

const parentOf = (path) => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '');
const join = (dir, name) => (dir ? `${dir}/${name}` : name);
const isUnder = (path, dir) => dir === '' || path === dir || path.startsWith(`${dir}/`);

/**
 * `host`: what review.js provides:
 *   message(text, tone), copy(text, what)
 *   comment(path, lines, body)   keep a review comment; path from the repository's top
 *   showCommit(id)               open a commit in History
 *   gitChanged()                 something was staged or discarded here
 */
export function createFiles({ api, host, fontSize }) {
  /** Per directory: what's open in the tree, and what is being looked for. */
  const memory = new Map();
  const state = {
    dir: null,
    listings: new Map(), // path -> listing
    marks: null, // the last api.fileMarks answer
    marked: new Map(), // path -> { mark, ... }
    changedDirs: new Set(), // directories with something changed in them
    key: null, // what the tree was drawn from
    naming: null, // { kind: 'file' | 'dir' | 'rename', dir, path, input }
    dragging: null, // the path being dragged
    filesOver: 0, // until when files from outside count as held over the tree
    found: null, // the last answer: { kind: 'names' | 'text', ... }
    findSeq: 0,
  };
  let findTimer = 0;
  let running = null;
  let again = false;

  const own = () => {
    if (!memory.has(state.dir)) {
      memory.set(state.dir, { open: new Set(), selected: '', find: '', byText: false, inside: '' });
    }
    return memory.get(state.dir);
  };
  const fail = (err) => host.message(errorText(err), 'bad');
  const attempt = (action) => Promise.resolve().then(action).catch(fail);

  // ---- the frame

  const element = el('div', 'review-view files-view');
  const bar = el('div', 'review-bar files-bar');
  const input = el('input', 'text-input files-find');
  input.type = 'search';
  input.placeholder = 'Find files';
  input.spellcheck = false;
  input.autocomplete = 'off';
  input.setAttribute('aria-label', 'Find files by name, or by what is in them');
  const segments = el('div', 'segments');
  const byName = button('segment', 'Names', 'Files whose path matches', () => setByText(false));
  const byText = button('segment', 'Text', 'Search in the files (Ctrl+Enter)', () => setByText(true));
  segments.append(byName, byText);
  const caseButton = button('segment find-option', 'Aa', 'Match case', () => toggleOption('matchCase'));
  const regexButton = button('segment find-option', '.*', 'Regular expression', () => toggleOption('regex'));
  const tools = el('span', 'files-tools');
  const more = iconButton('more', 'More', () => attempt(viewMenu));
  tools.append(
    iconButton('filePlus', 'New file', () => startNaming('file', targetDir())),
    iconButton('folderPlus', 'New folder', () => startNaming('dir', targetDir())),
    more,
  );
  bar.append(input, segments, caseButton, regexButton, tools);
  const scope = el('div', 'files-scope');
  scope.hidden = true;

  const tree = el('div', 'file-tree');
  tree.tabIndex = 0;
  tree.setAttribute('role', 'tree');
  tree.setAttribute('aria-label', 'Files');
  const results = el('div', 'file-results');
  results.tabIndex = 0;
  results.setAttribute('role', 'listbox');
  results.setAttribute('aria-label', 'Found files');
  results.hidden = true;
  const side = el('div', 'list-side tree-side');
  side.append(scope, tree, results);

  const documents = new Documents({
    api,
    fontSize,
    host: {
      message: host.message,
      copy: host.copy,
      showCommit: host.showCommit,
      inRepo: () => state.marks !== null,
      comment: (doc, lines, body) => {
        if (!state.marks) {
          host.message('Review comments need a git repository.', 'warn');
          return false;
        }
        host.comment(state.marks.prefix + doc.path, lines, body);
        return true;
      },
      changed: () => {
        split.classList.toggle('with-document', documents.active !== null);
        const path = documents.active?.path;
        if (path && path !== own().selected) attempt(() => reveal(path));
        // The first document makes the tree shorter.
        else if (path) rowOf(path)?.scrollIntoView({ block: 'nearest' });
      },
    },
  });
  const split = el('div', 'review-split files-split');
  split.append(side, documents.element);
  element.append(bar, split);

  // -------------------------------------------------------------------------
  // Loading

  function setDir(dir) {
    if (dir === state.dir) return;
    state.dir = dir;
    Object.assign(state, { marks: null, key: null, naming: null, found: null });
    state.listings = new Map();
    state.marked = new Map();
    state.changedDirs = new Set();
    state.findSeq++;
    tree.replaceChildren();
    if (dir) {
      const { find, byText: text } = own();
      input.value = find;
      paintFind();
      if (find) runFind(text);
    }
    documents.setDir(dir);
  }

  /** Look at the disk again. One at a time; asked meanwhile, it runs once more. */
  function refresh() {
    if (!state.dir) return Promise.resolve();
    if (running) {
      again = true;
      return running;
    }
    running = (async () => {
      do {
        again = false;
        await load();
      } while (again);
    })().finally(() => {
      running = null;
    });
    return running;
  }

  async function load() {
    const { dir } = state;
    const compact = recall('compact', true);
    const { open } = own();
    const [listings, marks] = await Promise.all([
      api.fileList(dir, ['', ...open], compact),
      api.fileMarks(dir).catch(() => null), // git's trouble isn't the tree's
    ]);
    if (dir !== state.dir) return;
    const fresh = new Map(listings.map((listing) => [listing.path, listing]));
    // A directory that was one row with its only child may be a row of its own
    // now. It's open if something in it is.
    for (;;) {
      const missing = [];
      for (const { entries } of fresh.values()) {
        for (const entry of entries) {
          if (entry.dir && !fresh.has(entry.path) && [...open].some((path) => path.startsWith(`${entry.path}/`))) {
            missing.push(entry.path);
          }
        }
      }
      if (!missing.length) break;
      for (const path of missing) open.add(path);
      const answer = await api.fileList(dir, missing, compact);
      if (dir !== state.dir) return;
      for (const listing of answer) fresh.set(listing.path, listing);
    }
    // Directories that are gone aren't open anymore.
    for (const path of [...open]) {
      const listing = fresh.get(path);
      if (listing?.error && !known(fresh, path)) {
        open.delete(path);
        fresh.delete(path);
      }
    }
    state.listings = fresh;
    state.marks = marks;
    state.marked = new Map((marks?.files ?? []).map((file) => [file.path, file]));
    state.changedDirs = new Set();
    for (const { path } of marks?.files ?? []) {
      for (let at = parentOf(path); at; at = parentOf(at)) state.changedDirs.add(at);
    }
    renderTree();
    await documents.refresh();
  }

  function known(listings, path) {
    for (const { entries } of listings.values()) if (entries.some((entry) => entry.path === path)) return true;
    return false;
  }

  // -------------------------------------------------------------------------
  // The tree

  /** The rows on show: [{ entry, depth }] and notes [{ note, depth }]. */
  function rows() {
    const all = [];
    const add = (path, depth) => {
      const listing = state.listings.get(path);
      if (!listing) return;
      if (listing.error) all.push({ note: listing.error, depth });
      for (const entry of listing.entries) {
        all.push({ entry, depth });
        if (entry.dir && own().open.has(entry.path)) add(entry.path, depth + 1);
      }
      if (listing.more) all.push({ note: `Only the first ${listing.entries.length} are listed. Find the others by name.`, depth });
      if (!listing.entries.length && !listing.error) all.push({ note: path ? 'Empty' : 'This folder is empty.', depth });
    };
    add('', 0);
    return all;
  }

  const renderTree = steady(tree, () => {
    // The row being typed in, or dragged, has to stay. So does the one files are held over:
    // the browser drops nothing on a row that was just replaced.
    if (state.naming || state.dragging || performance.now() < state.filesOver) return;
    const all = rows();
    const { open, selected } = own();
    const key = JSON.stringify([all, [...open], selected, state.marks?.files ?? null]);
    if (key === state.key) return;
    state.key = key;
    const top = tree.scrollTop;
    tree.replaceChildren(...all.map(({ entry, note, depth }) => (entry ? entryRow(entry, depth) : noteRow(note, depth))));
    tree.scrollTop = top;
  });

  const redraw = () => {
    state.key = null;
    renderTree();
  };

  function noteRow(text, depth) {
    const row = el('div', 'tree-note', text);
    row.style.setProperty('--depth', String(depth));
    return row;
  }

  function entryRow(entry, depth) {
    const { open, selected } = own();
    const isOpen = entry.dir && open.has(entry.path);
    const row = el('div', `tree-row ${entry.dir ? 'dir' : 'file'}`);
    row.dataset.path = entry.path;
    row.draggable = true;
    row.style.setProperty('--depth', String(depth));
    row.setAttribute('role', 'treeitem');
    row.setAttribute('aria-level', String(depth + 1));
    row.setAttribute('aria-selected', String(entry.path === selected));
    if (entry.dir) row.setAttribute('aria-expanded', String(isOpen));
    row.append(icon(entry.dir ? 'chevron' : 'file', entry.dir ? 'tree-chevron' : 'tree-icon'), el('span', 'tree-name', entry.name));
    const mark = state.marked.get(entry.path);
    if (entry.ignored) row.classList.add('ignored');
    if (mark) {
      const [letter, meaning] = MARKS[mark.mark];
      row.classList.add(`mark-${mark.mark}`);
      row.append(el('span', 'tree-mark', letter));
      row.title = `${entry.path}\n${meaning}`;
    } else {
      row.title = entry.ignored ? `${entry.path}\nIgnored by git` : entry.path;
      if (entry.dir && [...chain(entry)].some((path) => state.changedDirs.has(path))) {
        row.classList.add('mark-inside');
        if (!isOpen) row.append(el('span', 'tree-mark', '●'));
      }
    }
    return row;
  }

  /** The directories one row stands for. */
  function* chain(entry) {
    const count = entry.name.split('/').length;
    let at = entry.path;
    for (let i = 0; i < count; i++) {
      yield at;
      at = parentOf(at);
    }
  }

  const rowOf = (path) => [...tree.children].find((row) => row.dataset.path === path) ?? null;
  const rowAt = (target) => (target instanceof Element ? target.closest('.tree-row') : null);
  const isDir = (row) => row.classList.contains('dir');

  function select(path, { scroll = false } = {}) {
    own().selected = path;
    for (const row of tree.children) {
      if (row.classList.contains('tree-row')) row.setAttribute('aria-selected', String(row.dataset.path === path));
    }
    state.key = null;
    if (scroll) rowOf(path)?.scrollIntoView({ block: 'nearest' });
  }

  async function setOpen(path, open) {
    const set = own().open;
    if (open) set.add(path);
    else for (const other of [...set]) if (isUnder(other, path)) set.delete(other);
    if (open && !state.listings.has(path)) await refresh();
    else redraw();
  }

  /** Open the directories on the way to `path`, and select it. */
  async function reveal(path) {
    const { open } = own();
    let missing = false;
    own().selected = path;
    for (let at = parentOf(path); at; at = parentOf(at)) {
      // Part of a longer row? Then that row is the one to open.
      if (!open.has(at) && (known(state.listings, at) || at === parentOf(path))) {
        open.add(at);
        missing = true;
      }
    }
    if (missing) await refresh();
    select(path, { scroll: true });
  }

  const openFile = (path, options) => attempt(() => documents.open(path, options));

  function activateRow(row, options) {
    select(row.dataset.path);
    if (isDir(row)) attempt(() => setOpen(row.dataset.path, row.getAttribute('aria-expanded') !== 'true'));
    else openFile(row.dataset.path, options);
  }

  tree.addEventListener('click', (event) => {
    if (event.target instanceof Element && event.target.closest('input')) return;
    const row = rowAt(event.target);
    if (row) activateRow(row, { focus: false });
    else select('');
    if (!state.naming) tree.focus({ preventScroll: true, focusVisible: false });
  });
  tree.addEventListener('contextmenu', (event) => {
    if (event.target instanceof Element && event.target.closest('input')) return;
    event.preventDefault();
    const row = rowAt(event.target);
    if (row) select(row.dataset.path);
    attempt(() => rowMenu(row, { x: event.clientX, y: event.clientY }));
  });
  tree.addEventListener('keydown', (event) => {
    if (event.target !== tree || event.isComposing) return;
    const plain = !event.ctrlKey && !event.altKey && !event.metaKey;
    const onlyCtrl = event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey;
    const all = [...tree.querySelectorAll('.tree-row')];
    const at = all.findIndex((row) => row.getAttribute('aria-selected') === 'true');
    const row = all[at] ?? null;
    const go = (next) => {
      if (next) select(next.dataset.path, { scroll: true });
    };
    const keys = {
      ArrowDown: () => go(all[at + 1]),
      ArrowUp: () => go(all[Math.max(at - 1, 0)]),
      Home: () => go(all[0]),
      End: () => go(all.at(-1)),
      ArrowRight: () => {
        if (!row || !isDir(row)) return;
        if (row.getAttribute('aria-expanded') === 'true') go(all[at + 1]);
        else attempt(() => setOpen(row.dataset.path, true));
      },
      ArrowLeft: () => {
        if (!row) return;
        if (row.getAttribute('aria-expanded') === 'true') attempt(() => setOpen(row.dataset.path, false));
        else go(all.slice(0, at).findLast((one) => isDir(one) && isUnder(row.dataset.path, one.dataset.path)));
      },
      Enter: () => row && activateRow(row, { focus: true }),
      ' ': () => row && activateRow(row, { focus: false }),
      F2: () => row && startNaming('rename', parentOf(row.dataset.path), row.dataset.path),
      Delete: () => row && attempt(() => remove(row.dataset.path, isDir(row))),
      ContextMenu: () => {
        const box = (row ?? tree).getBoundingClientRect();
        attempt(() => rowMenu(row, { x: box.left + 24, y: Math.min(box.bottom, box.top + 24) }));
      },
    };
    const clipboard = {
      c: () => row && attempt(() => copy(row.dataset.path)),
      v: () => attempt(() => paste(targetDir())),
    }[event.key.toLowerCase()];
    if (onlyCtrl && clipboard) {
      event.preventDefault();
      if (!event.repeat) clipboard(); // held down, it would paste one copy after the other
    } else if (plain && keys[event.key] && !(event.shiftKey && event.key !== 'ContextMenu')) {
      event.preventDefault();
      keys[event.key]();
    } else if (plain && event.key.length === 1) {
      // Typing looks for a name, as in the sidebar.
      setByText(false);
      input.focus();
    }
  });

  // -------------------------------------------------------------------------
  // Making, renaming, deleting

  /** The directory new things go to: the selected one, or the one of the selected file. */
  function targetDir() {
    const { selected } = own();
    const row = rowOf(selected);
    if (!row) return '';
    return isDir(row) ? selected : parentOf(selected);
  }

  /** Ask for a name in the tree itself. `path`: what is being renamed. */
  function startNaming(kind, dir, path = null) {
    if (!state.dir) return;
    cancelNaming();
    clearFind();
    attempt(async () => {
      if (kind !== 'rename' && dir && !own().open.has(dir)) await setOpen(dir, true);
      const old = path ? rowOf(path) : null;
      if (kind === 'rename' && !old) return;
      const name = path ? path.split('/').pop() : '';
      const field = el('input', 'text-input tree-input');
      field.value = name;
      field.spellcheck = false;
      field.setAttribute('aria-label', { file: 'Name of the new file', dir: 'Name of the new folder', rename: 'New name' }[kind]);
      const row = el('div', 'tree-row naming');
      const beside = old ?? rowOf(dir);
      const depth = old ? Number(old.style.getPropertyValue('--depth')) : dir ? Number(beside?.style.getPropertyValue('--depth') ?? -1) + 1 : 0;
      row.style.setProperty('--depth', String(depth));
      row.append(icon(kind === 'dir' || (old && isDir(old)) ? 'folder' : 'file', 'tree-icon'), field);
      if (old) {
        old.hidden = true;
        old.after(row);
      } else if (beside) beside.after(row);
      else tree.prepend(row);
      state.naming = { kind, dir, path, row, old, busy: false };
      field.addEventListener('keydown', (event) => {
        event.stopPropagation();
        if (event.isComposing) return;
        if (event.key === 'Enter') finishNaming(field.value);
        else if (event.key === 'Escape') {
          cancelNaming();
          tree.focus({ preventScroll: true });
        } else return;
        event.preventDefault();
      });
      field.addEventListener('blur', () => {
        // Clicking elsewhere keeps a name that was typed, as in Explorer.
        if (field.value.trim() && field.value !== name && document.hasFocus()) finishNaming(field.value, { focus: false });
        else cancelNaming();
      });
      field.focus();
      const dot = name.lastIndexOf('.');
      field.setSelectionRange(0, dot > 0 && old && !isDir(old) ? dot : name.length);
      row.scrollIntoView({ block: 'nearest' });
    });
  }

  function cancelNaming() {
    const { naming } = state;
    if (!naming) return;
    state.naming = null;
    naming.row.remove();
    if (naming.old) naming.old.hidden = false;
    redraw();
  }

  async function finishNaming(value, { focus = true } = {}) {
    const mayFocus = askFocus();
    const { naming } = state;
    if (!naming || naming.busy) return;
    const name = value.trim().replaceAll('\\', '/').replace(/^\/+|\/+$/g, '');
    const path = join(naming.dir, name);
    if (!name || path === naming.path) {
      cancelNaming();
      return;
    }
    naming.busy = true;
    try {
      if (naming.kind === 'rename') await move(naming.path, path);
      else await api.fileCreate(state.dir, path, naming.kind === 'dir');
    } catch (err) {
      naming.busy = false;
      fail(err);
      // Still there to correct, unless the user has gone elsewhere.
      if (naming.row.contains(document.activeElement)) return;
      cancelNaming();
      return;
    }
    cancelNaming();
    own().selected = path;
    await attempt(refresh);
    focus &&= mayFocus();
    if (naming.kind === 'file') openFile(path, { focus });
    else {
      select(path, { scroll: true });
      if (focus) tree.focus({ preventScroll: true });
    }
  }

  async function move(from, to) {
    if (!(await documents.settle(from))) throw new Error('Save or drop your edits in it first.');
    await api.fileRename(state.dir, from, to);
    const { open } = own();
    for (const path of [...open]) {
      if (!isUnder(path, from)) continue;
      open.delete(path);
      open.add(to + path.slice(from.length));
    }
    await documents.renamed(from, to);
  }

  async function remove(path, dir) {
    const ok = await confirmDialog({
      title: dir ? 'Delete folder' : 'Delete file',
      message: `Move ${path}${dir ? ' and everything in it' : ''} to the Recycle Bin?`,
      confirmLabel: 'Delete',
      danger: true,
    });
    if (!ok) return;
    await api.fileDelete(state.dir, path);
    documents.removed(path);
    own().selected = '';
    await refresh();
  }

  // -------------------------------------------------------------------------
  // Copy and paste

  async function copy(path) {
    await api.fileCopy(state.dir, path);
    host.message(`Copied ${path.split('/').pop()}. Ctrl+V pastes it into the folder you select.`, 'good');
  }

  /** Copy what's on the clipboard into the directory `into`. */
  async function paste(into) {
    const { dir } = state;
    if (!dir) return;
    // A big folder takes a while. What comes of it takes this message's place.
    const slow = setTimeout(() => host.message('Copying…', 'info', COPYING_MS), 800);
    const { made, problem } = await api.filePaste(dir, into).finally(() => clearTimeout(slow));
    if (problem) host.message(problem, made.length ? 'warn' : 'bad');
    else host.message(`Pasted ${made.length === 1 ? made[0] : plural(made.length, 'item')}.`, 'good');
    if (!made.length || dir !== state.dir) return;
    if (parentOf(made[0])) own().open.add(parentOf(made[0]));
    await refresh();
    // A folder with only a folder in it shares its row.
    const row = [...tree.querySelectorAll('.tree-row')].find((one) => isUnder(one.dataset.path ?? '', made[0]));
    if (row) select(row.dataset.path, { scroll: true });
  }

  // -------------------------------------------------------------------------
  // Drag and drop

  function dropDir(event) {
    const row = rowAt(event.target);
    if (!row) return { dir: '', row: null };
    const dir = isDir(row) ? row.dataset.path : parentOf(row.dataset.path);
    return { dir, row: rowOf(dir) };
  }

  const clearDrop = () => {
    tree.classList.remove('drop');
    for (const row of tree.querySelectorAll('.drop')) row.classList.remove('drop');
  };

  tree.addEventListener('dragstart', (event) => {
    const row = rowAt(event.target);
    if (!row || state.naming) return;
    state.dragging = row.dataset.path;
    event.dataTransfer.setData(DRAG_TYPE, row.dataset.path);
    event.dataTransfer.effectAllowed = 'move';
  });
  tree.addEventListener('dragend', () => {
    state.dragging = null;
    clearDrop();
    redraw();
  });
  tree.addEventListener('dragover', (event) => {
    const { types } = event.dataTransfer;
    const files = types.includes('Files');
    if (!files && !types.includes(DRAG_TYPE)) return;
    const { dir, row } = dropDir(event);
    clearDrop();
    const from = state.dragging;
    if (from !== null && (parentOf(from) === dir || isUnder(dir, from))) return;
    event.preventDefault();
    event.stopPropagation();
    event.dataTransfer.dropEffect = files ? 'copy' : 'move';
    // The browser says so again many times a second, so this ends by itself.
    if (files) state.filesOver = performance.now() + 1000;
    (row ?? tree).classList.add('drop');
  });
  tree.addEventListener('dragleave', (event) => {
    if (tree.contains(event.relatedTarget)) return;
    clearDrop();
    state.filesOver = 0;
    renderTree();
  });
  tree.addEventListener('drop', (event) => {
    const { dir } = dropDir(event);
    clearDrop();
    state.filesOver = 0;
    const from = event.dataTransfer.getData(DRAG_TYPE);
    if (from) {
      event.preventDefault();
      state.dragging = null;
      const to = join(dir, from.split('/').pop());
      attempt(async () => {
        await move(from, to);
        own().selected = to;
        if (dir) own().open.add(dir);
        await refresh();
      });
    } else if (event.dataTransfer.files.length) {
      event.preventDefault();
      event.stopPropagation();
      const items = [...event.dataTransfer.items].filter((item) => item.kind === 'file');
      const dropped = items.map((item) => ({ file: item.getAsFile(), dir: item.webkitGetAsEntry?.()?.isDirectory }));
      attempt(() => copyIn(dropped, dir));
    }
  });
  // A file dropped anywhere else would replace this page with it.
  for (const type of ['dragover', 'drop']) {
    window.addEventListener(type, (event) => {
      if (event.defaultPrevented || !event.dataTransfer?.types.includes('Files')) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = 'none';
    });
  }

  async function copyIn(dropped, dir) {
    let copied = 0;
    const problems = [];
    for (const { file, dir: isFolder } of dropped) {
      if (!file) continue;
      if (isFolder) problems.push(`${file.name} is a folder: copy it in File Explorer and paste it here`);
      else if (file.size > MAX_DROP) problems.push(`${file.name} is over 25 MB: copy it in File Explorer and paste it here`);
      else {
        try {
          await api.fileImport(state.dir, join(dir, file.name), new Uint8Array(await file.arrayBuffer()));
          copied++;
        } catch (err) {
          problems.push(errorText(err));
        }
      }
    }
    if (dir) own().open.add(dir);
    await refresh();
    if (problems.length) host.message(problems.join(' · '), 'warn');
    else host.message(`Copied ${copied === 1 ? 'the file' : `${copied} files`} here.`, 'good');
  }

  // -------------------------------------------------------------------------
  // Menus

  async function rowMenu(row, at) {
    const path = row?.dataset.path ?? '';
    const dir = !row || isDir(row);
    const into = dir ? path : parentOf(path);
    const mark = state.marked.get(path);
    const items = [
      { label: 'New file…', value: 'file' },
      { label: 'New folder…', value: 'dir' },
      dir && { label: 'Find in this folder…', value: 'find' },
      row && { label: 'Copy', keys: 'Ctrl+C', value: 'copy', separatorBefore: true },
      { label: 'Paste', keys: 'Ctrl+V', value: 'paste', separatorBefore: !row },
      row && { label: 'Rename…', keys: 'F2', value: 'rename', separatorBefore: true },
      row && { label: 'Delete…', keys: 'Del', danger: true, value: 'delete' },
      mark?.unstaged && { label: 'Stage', value: 'stage', separatorBefore: true },
      mark?.staged && { label: 'Unstage', value: 'unstage', separatorBefore: !mark.unstaged },
      mark?.unstaged && mark.mark !== 'conflicted' && {
        label: mark.mark === 'new' ? 'Discard: delete this new file…' : 'Discard changes…',
        value: 'discard',
      },
      row && { label: 'Copy path', value: 'path', separatorBefore: true },
      row && { label: 'Copy relative path', value: 'relative' },
      row && { label: 'Show in File Explorer', value: 'reveal' },
    ];
    const picked = await showMenu({ anchor: at, title: path.split('/').pop() || 'This folder', items });
    if (picked === 'file' || picked === 'dir') startNaming(picked, into);
    else if (picked === 'find') findIn(path);
    else if (picked === 'copy') await copy(path);
    else if (picked === 'paste') await paste(into);
    else if (picked === 'rename') startNaming('rename', parentOf(path), path);
    else if (picked === 'delete') await remove(path, dir);
    else if (picked === 'stage') await git(api.gitStage, path);
    else if (picked === 'unstage') await git(api.gitUnstage, path);
    else if (picked === 'discard') await discard(path, mark);
    else if (picked === 'path') await host.copy(fullPath(path), 'the path');
    else if (picked === 'relative') await host.copy(path, 'the relative path');
    else if (picked === 'reveal') await api.fileReveal(state.dir, path);
  }

  function fullPath(path) {
    const separator = state.dir.includes('\\') ? '\\' : '/';
    return `${state.dir.replace(/[\\/]$/, '')}${separator}${path.replaceAll('/', separator)}`;
  }

  async function git(call, path) {
    await call(state.dir, [state.marks.prefix + path]);
    await gitDone();
  }

  async function gitDone() {
    host.gitChanged();
    await refresh();
  }

  async function discard(path, mark) {
    const fresh = mark.mark === 'new';
    const ok = await confirmDialog({
      title: 'Discard changes',
      message: fresh
        ? `${path} is new. Discarding deletes it, and this can't be undone.`
        : `Unstaged changes in ${path} are thrown away. This can't be undone.`,
      confirmLabel: 'Discard',
      danger: true,
    });
    if (!ok) return;
    await api.fileDiscard(state.dir, path);
    await gitDone();
  }

  async function viewMenu() {
    const compact = recall('compact', true);
    const picked = await showMenu({
      anchor: more,
      items: [
        { label: `${compact ? '✓ ' : ''}One row for folders with only a folder in them`, value: 'compact' },
        { label: 'Close all folders', value: 'collapse' },
        { label: 'Look for changes now', value: 'refresh', separatorBefore: true },
      ],
    });
    if (picked === 'compact') remember('compact', !compact);
    else if (picked === 'collapse') own().open.clear();
    if (picked) await refresh();
  }

  // -------------------------------------------------------------------------
  // Finding

  function paintFind() {
    const { byText: text, inside } = own();
    byName.setAttribute('aria-pressed', String(!text));
    byText.setAttribute('aria-pressed', String(text));
    for (const node of [caseButton, regexButton]) node.hidden = !text;
    caseButton.setAttribute('aria-pressed', String(recall('matchCase', false)));
    regexButton.setAttribute('aria-pressed', String(recall('regex', false)));
    input.placeholder = text ? 'Search in the files' : 'Find files';
    scope.hidden = !(text && inside);
    if (!scope.hidden) {
      scope.replaceChildren(
        el('span', 'files-scope-text', `Only in ${inside}`),
        button('icon-button', '×', 'Search everywhere', () => {
          own().inside = '';
          paintFind();
          runFind(true);
        }),
      );
    }
    const looking = Boolean(input.value.trim());
    results.hidden = !looking;
    tree.hidden = looking;
  }

  function setByText(text) {
    if (!state.dir) return;
    own().byText = text;
    paintFind();
    runFind(text);
    input.focus();
  }

  function toggleOption(name) {
    remember(name, !recall(name, false));
    paintFind();
    runFind(true);
    input.focus();
  }

  function clearFind() {
    if (!input.value) return;
    input.value = '';
    own().find = '';
    state.findSeq++;
    state.found = null;
    results.replaceChildren();
    paintFind();
  }

  function findIn(dir) {
    own().inside = dir;
    setByText(true);
    input.select();
  }

  function runFind(text, delay = 0) {
    clearTimeout(findTimer);
    const seq = ++state.findSeq;
    const query = text ? input.value : input.value.trim();
    own().find = input.value;
    paintFind();
    if (!query.trim()) return;
    findTimer = setTimeout(async () => {
      const { dir } = state;
      try {
        const answer = text
          ? await api.fileSearch(dir, {
              text: query,
              regex: recall('regex', false),
              matchCase: recall('matchCase', false),
              inside: own().inside,
            })
          : await api.fileFind(dir, query);
        if (seq !== state.findSeq) return;
        state.found = answer;
        if (text) renderText(answer);
        else renderNames(answer);
      } catch (err) {
        if (seq === state.findSeq) results.replaceChildren(el('p', 'review-empty', errorText(err)));
      }
    }, delay);
  }

  function resultRow(className, path, line = null) {
    const row = el('div', `file-row ${className}`);
    row.dataset.path = path;
    if (line !== null) row.dataset.line = String(line);
    row.setAttribute('role', 'option');
    row.setAttribute('aria-selected', 'false');
    return row;
  }

  function showResults(rows, none, more) {
    if (!rows.length) rows.push(el('p', 'review-empty', none));
    if (more) rows.push(el('p', 'diff-note', 'There are more. Type a little more to narrow it down.'));
    results.replaceChildren(...rows);
    results.scrollTop = 0;
    const first = results.querySelector('[role="option"]');
    first?.setAttribute('aria-selected', 'true');
  }

  function renderNames({ files, more: cut }) {
    showResults(
      files.map((path) => {
        const row = resultRow('found-name', path);
        row.append(icon('file', 'tree-icon'), el('span', 'file-name', path.split('/').pop()), el('span', 'file-dir', parentOf(path)));
        row.title = path;
        return row;
      }),
      'No file has that in its path.',
      cut,
    );
  }

  function renderText({ files, more: cut }) {
    const rows = [];
    for (const { path, lines } of files) {
      const head = el('div', 'found-file');
      head.append(el('span', 'file-name', path.split('/').pop()), el('span', 'file-dir', parentOf(path)), el('span', 'count', lines.length));
      head.title = path;
      rows.push(head);
      for (const { line, start, end, text } of lines) {
        const row = resultRow('found-line', path, line);
        const code = el('span', 'found-text');
        // The indentation says little here.
        const indent = Math.min(text.length - text.trimStart().length, start);
        const stop = end ?? start;
        code.append(text.slice(indent, start), el('mark', null, text.slice(start, stop)), text.slice(stop));
        row.append(el('span', 'found-number', line), code);
        rows.push(row);
      }
    }
    showResults(rows, 'Nothing found.', cut);
  }

  function openResult(row, focus) {
    for (const other of results.querySelectorAll('[role="option"]')) other.setAttribute('aria-selected', String(other === row));
    const line = row.dataset.line ? Number(row.dataset.line) : null;
    openFile(row.dataset.path, { line, focus });
  }

  input.addEventListener('input', () => {
    const { byText: text } = own();
    if (!text) runFind(false, FIND_DELAY);
    else if (input.value.trim().length >= SEARCH_FROM || !input.value) runFind(true, SEARCH_DELAY);
    else paintFind();
  });
  input.addEventListener('keydown', (event) => {
    if (event.isComposing) return;
    const chosen = () => results.querySelector('[role="option"][aria-selected="true"]');
    if (event.key === 'Enter' && event.ctrlKey) setByText(true);
    else if (event.key === 'Enter') {
      const row = chosen();
      if (own().byText && !row) runFind(true);
      else if (row) openResult(row, true);
    } else if (event.key === 'ArrowDown' && !results.hidden) results.focus();
    else if (event.key === 'ArrowDown') tree.focus();
    else if (event.key === 'Escape' && input.value) clearFind();
    else if (event.key === 'Escape') tree.focus();
    else return;
    event.preventDefault();
    event.stopPropagation();
  });
  results.addEventListener('click', (event) => {
    const row = event.target instanceof Element ? event.target.closest('[role="option"]') : null;
    if (row) openResult(row, false);
  });
  results.addEventListener('keydown', (event) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const all = [...results.querySelectorAll('[role="option"]')];
    const at = all.findIndex((row) => row.getAttribute('aria-selected') === 'true');
    const next = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: all.length - 1 }[event.key];
    if (event.key === 'Enter' && all[at]) openResult(all[at], true);
    else if (event.key === 'Escape' || (event.key === 'ArrowUp' && at <= 0)) input.focus();
    else if (next !== undefined && all[next]) {
      all[at]?.setAttribute('aria-selected', 'false');
      all[next].setAttribute('aria-selected', 'true');
      all[next].scrollIntoView({ block: 'nearest' });
    } else if (event.key.length === 1) {
      input.focus();
      return; // the key goes on into the box
    } else return;
    event.preventDefault();
  });

  // Keys for the whole view, before the editor sees them.
  element.addEventListener(
    'keydown',
    (event) => {
      if (event.isComposing) return;
      const key = event.key.toLowerCase();
      if (event.ctrlKey && !event.altKey && !event.shiftKey && key === 's') {
        attempt(() => documents.saveNow());
      } else if (event.ctrlKey && !event.altKey && !event.shiftKey && key === 'p') {
        setByText(false);
        input.select();
      } else if (event.ctrlKey && !event.altKey && (key === 'z' || (key === 'y' && !event.shiftKey))) {
        if (!documents.undo(event.target, key === 'y' || event.shiftKey)) return;
      } else if (event.ctrlKey && event.shiftKey && !event.altKey && key === 'm') documents.switchMode();
      else if (event.altKey && !event.ctrlKey && !event.shiftKey && key === 'z') documents.toggleWordWrap();
      else if (event.ctrlKey && !event.altKey && !event.shiftKey && key === 'f' && !documents.element.contains(event.target)) {
        input.focus();
        input.select();
      } else return;
      event.preventDefault();
      event.stopPropagation();
    },
    true,
  );

  return {
    element,
    setDir,
    refresh,
    focus() {
      if (documents.active) documents.focus();
      else tree.focus({ preventScroll: true });
    },
    setFontSize: (px) => documents.setFontSize(px),
    /** Open a file of the directory on show. `options`: like Documents.open. */
    open: (path, options) => documents.open(path, options),
    /** Save everything; resolves to how many documents still aren't saved. */
    flush: () => documents.flush(),
    /** Open a file named from the repository's top. False when it's outside this directory. */
    async openInRepo(path, options) {
      const mayFocus = askFocus();
      if (!state.marks) await refresh();
      const prefix = state.marks?.prefix ?? '';
      if (!path.startsWith(prefix)) return false;
      await documents.open(path.slice(prefix.length), { focus: mayFocus(), ...options });
      return true;
    },
    describe: () => documents.describe(),
  };
}
