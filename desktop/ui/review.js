// The panel right of the terminals. Its first view is Files (files.js): the
// active tab's directory. The others are the review panel: what changed in the
// repository (Changes), its commits and their graph (History), and its
// worktrees. It follows the tab you're in and refreshes by itself.
//
// Hard rules (CLAUDE.md):
// - It never writes to a session. "Copy review" puts your comments on the
//   clipboard; pasting them into a CLI is up to you.
// - git runs only through the backend, and what changes something (stage,
//   discard, commit, push, pull, worktrees) only when its button is clicked.
// - Paths, code, commit messages and git's errors are untrusted text.

import { CommentStore, placeText, reviewText } from './comments.js';
import { DiffView } from './diffview.js';
import { confirmDialog, showMenu, worktreeDialog } from './dialogs.js';
import { createFiles } from './files.js';
import { HistoryView } from './history.js';
import { icon } from './icons.js';
import { button, el, fileRow, listKeys, plural, steady } from './reviewparts.js';
import { copyText } from './terminals.js';

const STORAGE = { width: 'cliws.reviewWidth', open: 'cliws.reviewOpen', view: 'cliws.reviewView' };
const MIN_WIDTH = 340; // px
const LISTED = 8; // files named in the discard question

const SECTIONS = [
  { id: 'conflicted', title: 'Conflicts', source: 'conflicted' },
  { id: 'staged', title: 'Staged', source: 'staged' },
  { id: 'unstaged', title: 'Changes', source: 'unstaged' },
];

function iconButton(name, title, onClick) {
  const node = button('icon-button', null, title, onClick);
  node.setAttribute('aria-label', title.replace(/\s*\(.*\)$/, ''));
  const svg = icon(name, 'button-svg');
  if (svg) node.append(svg);
  return node;
}

function errorText(err) {
  if (typeof err === 'string') return err;
  return err?.message || String(err ?? 'Something went wrong.');
}

/**
 * `root`: the panel's element. `host`: what app.js provides:
 *   message(text, tone)          show a status message
 *   resized()                    the terminals have another size now
 *   focusTerminal()              give focus back to the active terminal
 *   workspaceAt()                the active tab's workspace name, or null
 *   openMenu(dir, anchor)        the "what to run here" menu for a folder
 *   sessionsIn(dir)              how many tabs are open in a folder
 *   workspacesChanged()          the workspace list changed
 *   gitChanged()                 git's status changed
 *   opened(view)                 the view on show, or null when the panel closed
 */
export function createReview({ root, api, host, fontSize }) {
  const store = new CommentStore();
  /** Per folder: what's being compared, the file being read, the commit message being written. */
  const memory = new Map();
  /** Per repository: path -> the stamp the file had when the user last looked at it. */
  const looked = new Map();
  const state = {
    open: false,
    view: 'changes',
    reviewView: 'changes', // the last one that isn't Files
    dir: null,
    changes: null, // the last api.gitChanges answer
    since: null, // files changed since the base branch, when that's what is compared
    bases: null,
    worktrees: null,
    listKey: null,
    diffKey: null,
    again: false, // refresh once more when the running one is done
    acting: null, // the name of the git action that is running
    carry: null, // paths that stay looked at while they're staged or unstaged
  };

  const recall = () => {
    if (!memory.has(state.dir)) {
      memory.set(state.dir, { compare: 'work', base: null, section: null, path: null, message: '' });
    }
    return memory.get(state.dir);
  };
  const repoRoot = () => state.changes?.root ?? null;
  const lookedAt = () => {
    const key = repoRoot();
    if (!looked.has(key)) looked.set(key, new Map());
    return looked.get(key);
  };

  // ---- the panel's frame

  const divider = el('div', 'review-divider');
  divider.title = 'Drag to resize; double-click for the usual width';
  const tabs = {
    files: button('review-tab', 'Files', 'Browse, read and edit the files of this tab (Ctrl+Shift+E)', () => setView('files')),
    changes: button('review-tab', 'Changes', null, () => setView('changes')),
    history: button('review-tab', 'History', null, () => setView('history')),
    worktrees: button('review-tab', 'Worktrees', null, () => setView('worktrees')),
  };
  const head = el('div', 'review-head');
  const tabBox = el('div', 'review-tabs');
  tabBox.append(...Object.values(tabs));
  const expand = iconButton('expand', 'Use the whole width', () => setWide(!root.classList.contains('wide')));
  head.append(
    tabBox,
    iconButton('refresh', 'Refresh now (it also refreshes by itself)', () => refresh()),
    expand,
    iconButton('close', 'Close', () => toggle(false)),
  );
  const errorBox = el('div', 'review-error');
  errorBox.setAttribute('role', 'alert');
  errorBox.hidden = true;
  const errorLine = el('div', 'review-error-text');
  errorBox.append(errorLine, button('icon-button', '×', 'Close', () => showError(null)));
  const nothing = el('p', 'review-empty review-none');
  nothing.hidden = true;

  // ---- Changes

  const compare = el('select', 'folder-select compare');
  compare.title = 'What to compare';
  compare.setAttribute('aria-label', 'What to compare');
  compare.addEventListener('change', () => {
    const own = recall();
    if (compare.value === 'work') own.compare = 'work';
    else Object.assign(own, { compare: 'branch', base: compare.value.slice('since:'.length) });
    state.since = null;
    state.listKey = null;
    refresh();
  });
  const summary = el('span', 'review-summary');
  const lookedButton = button('link-button', 'Mark all as looked at', 'Clear the dots; a file gets one again when it changes', () => {
    for (const { section, file } of listed()) look(section, file);
    renderList();
  });
  const changesBar = el('div', 'review-bar');
  changesBar.append(compare, summary, lookedButton);

  const message = el('textarea', 'text-input commit-message');
  message.rows = 2;
  message.placeholder = 'Commit message';
  message.setAttribute('aria-label', 'Commit message');
  message.addEventListener('input', () => {
    recall().message = message.value;
    paintCommitBox();
  });
  message.addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && event.ctrlKey && !event.isComposing) {
      event.preventDefault();
      commit();
    }
  });
  const commitButton = button('primary', 'Commit', null, () => commit());
  const pullButton = button('', 'Pull', null, () => act('Pulling', (dir) => api.gitPull(dir), 'Up to date with the remote.'));
  const pushButton = button('', 'Push', null, () => act('Pushing', (dir) => api.gitPush(dir), 'Pushed.'));
  const fetchButton = button('', 'Fetch', 'Ask the remote what is new, without changing your branch', () =>
    act('Fetching', (dir) => api.gitFetch(dir), 'Fetched.'),
  );
  const commitRow = el('div', 'commit-actions');
  commitRow.append(commitButton, el('span', 'spacer'), fetchButton, pullButton, pushButton);
  const commitBox = el('div', 'commit-box');
  commitBox.append(message, commitRow);

  const files = el('div', 'file-list files');
  files.tabIndex = 0;
  files.setAttribute('role', 'listbox');
  files.setAttribute('aria-label', 'Changed files');
  files.addEventListener('click', (event) => {
    if (!(event.target instanceof Element) || event.target.closest('button')) return;
    const row = event.target.closest('.file-row');
    if (row) openFile(row.dataset.section, row.dataset.path);
  });
  listKeys(files, '.file-row', (row) => openFile(row.dataset.section, row.dataset.path));

  const diffHead = el('div', 'diff-head');
  const diffPath = el('span', 'diff-path');
  const openButton = button('link-button', 'Open file', 'Open the whole file in Files', () => openInFiles(recall().path));
  const fileComment = button('link-button', 'Comment on file', 'Comment on the file as a whole', () => diff.commentOnFile());
  diffHead.append(diffPath, openButton, fileComment);
  diffHead.hidden = true;
  const diff = new DiffView({ store, onComments: commentsChanged });
  const diffSide = el('div', 'diff-side');
  diffSide.append(diffHead, diff.element);
  const listSide = el('div', 'list-side');
  listSide.append(commitBox, files);
  const split = el('div', 'review-split');
  split.append(listSide, diffSide);
  const changesView = el('div', 'review-view changes-view');
  changesView.append(changesBar, split);

  // ---- History

  const history = new HistoryView({
    api,
    store,
    host: {
      showPending: () => {
        recall().compare = 'work';
        state.listKey = null;
        setView('changes');
      },
      showError,
      copy,
      onComments: commentsChanged,
    },
  });

  // ---- Worktrees

  const worktreeList = el('div', 'worktree-list');
  const worktreesView = el('div', 'review-view worktrees-view');
  const worktreesBar = el('div', 'review-bar');
  const newWorktreeButton = button('', '+ New worktree', 'Another folder of this repository, on its own branch', () => newWorktree());
  worktreesBar.append(newWorktreeButton);
  worktreesView.append(
    worktreesBar,
    el(
      'p',
      'review-hint',
      'A worktree is another folder of the same repository on its own branch. Run a CLI in each and they never touch each other’s files.',
    ),
    worktreeList,
  );

  // ---- Files

  const filesView = createFiles({
    api,
    fontSize,
    host: {
      message: host.message,
      copy,
      gitChanged: () => host.gitChanged(),
      showCommit(id) {
        setView('history');
        history.goTo({ scope: id, path: null, id: null }).catch(showError);
      },
      comment(path, lines, body) {
        const quoted = lines.map(({ number, text }) => ({ kind: 'same', old: number, new: number, text }));
        // `whole`: about the file, not about a change in it.
        store.add(repoRoot(), { scope: 'work', path, lines: quoted, body, whole: true });
        commentsChanged();
        host.message('Added. Copy review puts it on the clipboard with the others.', 'good');
      },
    },
  });

  // ---- comments, at the bottom of every view

  const notes = el('div', 'review-notes');
  const notesCount = button('link-button', '', 'Go to a comment', () => commentMenu());
  notes.append(
    notesCount,
    el('span', 'spacer'),
    button('', 'Clear', 'Delete all comments', () => clearComments()),
    button('primary', 'Copy review', 'Copy every comment with its file and lines, to paste into your CLI', () => copyReview()),
  );
  notes.hidden = true;

  const views = { files: filesView.element, changes: changesView, history: history.element, worktrees: worktreesView };
  root.append(divider, head, errorBox, nothing, ...Object.values(views), notes);

  // -------------------------------------------------------------------------
  // Opening, closing, size

  function applyWidth(px) {
    if (px) root.parentElement.style.setProperty('--review-width', `${Math.round(px)}px`);
    else root.parentElement.style.removeProperty('--review-width');
  }

  function saved(key) {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  }

  function save(key, value) {
    try {
      if (value === null) localStorage.removeItem(key);
      else localStorage.setItem(key, String(value));
    } catch {
      // Not remembered, then.
    }
  }

  divider.addEventListener('pointerdown', (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    divider.setPointerCapture(event.pointerId);
    const right = root.getBoundingClientRect().right;
    let width = null;
    const move = (at) => {
      width = Math.max(MIN_WIDTH, right - at.clientX);
      applyWidth(width);
    };
    const stop = () => {
      divider.removeEventListener('pointermove', move);
      if (width !== null) save(STORAGE.width, Math.round(width));
      host.resized();
    };
    divider.addEventListener('pointermove', move);
    divider.addEventListener('lostpointercapture', stop, { once: true });
  });
  divider.addEventListener('dblclick', () => {
    applyWidth(null);
    save(STORAGE.width, null);
    host.resized();
  });

  function setWide(wide) {
    root.classList.toggle('wide', wide);
    document.body.classList.toggle('review-wide', wide && state.open);
    expand.title = wide ? 'Show the terminals again' : 'Use the whole width';
  }

  function toggle(open = !state.open, { focus = false } = {}) {
    if (open === state.open) return;
    if (!open) filesView.flush().catch(showError);
    const hadFocus = root.contains(document.activeElement);
    state.open = open;
    root.hidden = !open;
    document.body.classList.toggle('review-open', open);
    document.body.classList.toggle('review-wide', open && root.classList.contains('wide'));
    save(STORAGE.open, open);
    host.opened(open ? state.view : null);
    host.resized();
    if (open) {
      refresh();
      if (focus) focusView();
    } else if (hadFocus) {
      host.focusTerminal();
    }
  }

  function focusView() {
    ({ files: filesView, changes: files, history: history.list, worktrees: newWorktreeButton })[state.view].focus({ preventScroll: true });
  }

  function setView(view) {
    if (state.view === 'files' && view !== 'files') filesView.flush().catch(showError);
    state.view = view;
    if (view !== 'files') state.reviewView = view;
    save(STORAGE.view, view);
    showError(null);
    // "Not a repository" is about the others: Files works anywhere.
    if (view === 'files' && state.dir) showNothing(null);
    paintViews();
    if (state.open) host.opened(view);
    refresh();
  }

  /** The Files or the Review button (or key): show it, or close the panel if it's there. */
  function toggleGroup(group, options) {
    const there = (state.view === 'files') === (group === 'files');
    if (state.open && there) {
      toggle(false);
      return;
    }
    if (!there) setView(group === 'files' ? 'files' : state.reviewView);
    if (!state.open) toggle(true, options);
    else if (options?.focus) focusView();
  }

  /** Open a file of the repository in Files. `path` is from its top folder. */
  async function openInFiles(path, options) {
    try {
      setView('files');
      if (!(await filesView.openInRepo(path, options))) {
        setView(state.reviewView);
        host.message(`${path} isn't in this tab's folder.`, 'warn');
      }
    } catch (err) {
      showError(err);
    }
  }

  function paintViews() {
    for (const [name, tab] of Object.entries(tabs)) {
      tab.setAttribute('aria-pressed', String(name === state.view));
      views[name].hidden = name !== state.view || !nothing.hidden;
    }
  }

  function showNothing(text) {
    nothing.textContent = text ?? '';
    nothing.hidden = !text;
    paintViews();
    paintNotes();
  }

  function showError(err) {
    errorLine.textContent = err === null ? '' : errorText(err);
    errorBox.hidden = err === null;
  }

  // -------------------------------------------------------------------------
  // Loading

  /** Follow another folder: the active tab's, or the selected workspace's. */
  function setDir(dir) {
    if (dir === state.dir) return;
    state.dir = dir;
    Object.assign(state, { changes: null, since: null, bases: null, worktrees: null, listKey: null, diffKey: null });
    history.setDir(dir);
    filesView.setDir(dir);
    diff.clear('');
    diffHead.hidden = true;
    files.replaceChildren();
    worktreeList.replaceChildren();
    summary.textContent = '';
    compare.replaceChildren();
    showError(null);
    message.value = dir ? recall().message : '';
    tabs.changes.textContent = 'Changes';
    showNothing(dir ? null : 'Open a tab or select a workspace to see its changes.');
    paintCommitBox();
    refresh();
  }

  /** The refresh that is running, if any. */
  let running = null;

  /** Load what the open view shows. One at a time; asked again meanwhile, it runs once more. */
  function refresh() {
    if (!state.open || !state.dir) return Promise.resolve();
    if (running) {
      state.again = true;
      return running;
    }
    running = (async () => {
      do {
        state.again = false;
        await load();
      } while (state.again);
    })().finally(() => {
      running = null;
    });
    return running;
  }

  async function load() {
    const { dir, view } = state;
    const current = () => dir === state.dir;
    if (!dir) return;
    if (view === 'files') {
      try {
        await filesView.refresh();
        // Comments belong to a repository, if there is one.
        if (current() && state.changes === null) {
          const changes = await api.gitChanges(dir).catch(() => null);
          if (!current() || !changes) return;
          state.changes = changes;
          paintNotes();
        }
      } catch (err) {
        if (current()) showError(err);
      }
      return;
    }
    try {
      const changes = await api.gitChanges(dir);
      if (!current()) return;
      state.changes = changes;
      showNothing(null);
      paintCount();
      paintCommitBox();
      if (view === 'changes') await loadChanges(dir);
      else if (view === 'history') await history.refresh(changes.root);
      else {
        const worktrees = await api.gitWorktrees(dir);
        if (current()) renderWorktrees(worktrees);
      }
    } catch (err) {
      if (!current()) return;
      // Without an answer there's nothing to show; with an old one, keep it and say what's wrong.
      if (state.changes === null) showNothing(errorText(err));
      else showError(err);
    }
  }

  async function loadChanges(dir) {
    if (!state.bases) {
      const bases = await api.gitBases(dir);
      if (dir !== state.dir) return;
      state.bases = bases;
    }
    const own = recall();
    // The branch it was compared with may be gone.
    if (own.compare === 'branch' && !state.bases.all.includes(own.base)) own.compare = 'work';
    if (own.compare === 'branch') {
      const since = await api.gitChangesSince(dir, own.base);
      if (dir !== state.dir) return;
      state.since = since;
    }
    renderCompare();
    const key = JSON.stringify([own.compare, own.base, own.compare === 'work' ? state.changes : state.since]);
    if (key !== state.listKey) {
      state.listKey = key;
      for (const { section, file } of listed()) if (state.carry?.has(file.path)) look(section, file);
      renderList();
    }
    await showDiff();
  }

  // -------------------------------------------------------------------------
  // Changes: the list

  /** The files on show, in order: [{ section, source, file }]. */
  function listed() {
    const own = recall();
    if (own.compare === 'branch') {
      return (state.since ?? []).map((file) => ({ section: 'branch', source: { kind: 'branch', base: own.base }, file }));
    }
    if (!state.changes) return [];
    return SECTIONS.flatMap(({ id, source }) => state.changes[id].map((file) => ({ section: id, source: { kind: source }, file })));
  }

  const sourceOf = ({ source, file }) =>
    file.kind === 'untracked' || file.kind === 'repository' ? { kind: 'untracked' } : source;

  function look(section, file) {
    lookedAt().set(`${section === 'staged' ? 'staged' : 'disk'}:${file.path}`, file.stamp);
  }

  /** Why a file deserves a look, or null. */
  function freshness(section, file) {
    const stamp = lookedAt().get(`${section === 'staged' ? 'staged' : 'disk'}:${file.path}`);
    if (stamp === file.stamp) return null;
    return stamp === undefined ? "You haven't looked at this yet" : 'Changed since you last looked at it';
  }

  function renderCompare() {
    const own = recall();
    const { default: base, all } = state.bases;
    const names = base ? [base, ...all.filter((name) => name !== base)] : all;
    const options = [['work', 'Uncommitted changes'], ...names.map((name) => [`since:${name}`, `Whole branch, since ${name}`])];
    const key = JSON.stringify(options);
    if (compare.dataset.key !== key || compare.options.length !== options.length) {
      compare.dataset.key = key;
      compare.replaceChildren(
        ...options.map(([value, text]) => {
          const option = el('option', null, text);
          option.value = value;
          return option;
        }),
      );
    }
    compare.value = own.compare === 'work' ? 'work' : `since:${own.base}`;
  }

  function renderList() {
    const own = recall();
    const all = listed();
    if (!all.some(({ section, file }) => section === own.section && file.path === own.path)) {
      // The file moved to another section (it was staged, say), or it's gone: start with what isn't staged yet.
      const next = all.find(({ file }) => file.path === own.path) ?? all.find(({ section }) => section === 'unstaged') ?? all[0];
      if (!diff.editing) Object.assign(own, { section: next?.section ?? null, path: next?.file.path ?? null });
    }
    renderRows();
    // Comparing the branch, there's nothing to commit, but you may want to push it.
    message.hidden = own.compare === 'branch';
    commitButton.hidden = own.compare === 'branch';

    const paths = new Set(all.map(({ file }) => file.path));
    const fresh = all.filter(({ section, file }) => freshness(section, file)).length;
    summary.textContent = paths.size ? plural(paths.size, 'file') + (fresh ? `, ${fresh} to look at` : '') : '';
    lookedButton.hidden = !fresh;
  }

  const renderRows = steady(files, () => {
    if (!state.changes) return; // another folder meanwhile
    const own = recall();
    const all = listed();
    const top = files.scrollTop;
    const nodes = [];
    if (own.compare === 'branch') {
      for (const entry of all) nodes.push(rowFor(entry));
    } else {
      for (const { id, title } of SECTIONS) {
        const entries = all.filter((entry) => entry.section === id);
        if (!entries.length) continue;
        nodes.push(sectionTitle(id, title, entries), ...entries.map(rowFor));
      }
    }
    if (!all.length) {
      nodes.push(el('p', 'review-empty', own.compare === 'branch' ? `Nothing changed since ${own.base}.` : 'No uncommitted changes.'));
    } else if (own.compare === 'work' && state.changes.truncated) {
      nodes.push(el('p', 'diff-note', 'There are more changed files than fit here. Is something missing from .gitignore?'));
    }
    files.replaceChildren(...nodes);
    files.scrollTop = top;
  });

  function rowFor({ section, file }) {
    const own = recall();
    const actions = [];
    const add = (name, title, action) => {
      const node = iconButton(name, title, action);
      node.tabIndex = -1;
      actions.push(node);
    };
    if (section === 'staged') add('minus', 'Unstage', () => moveFiles(api.gitUnstage, [file]));
    if (section === 'unstaged' && file.kind !== 'repository') {
      add('undo', file.kind === 'untracked' ? 'Delete this new file…' : 'Discard its changes…', () => discard([file]));
      add('plus', 'Stage', () => moveFiles(api.gitStage, [file]));
    }
    if (section === 'conflicted') add('plus', 'Stage: marks the conflicts as resolved', () => moveFiles(api.gitStage, [file]));
    const row = fileRow(file, {
      selected: section === own.section && file.path === own.path,
      comments: store.forFile(repoRoot(), 'work', file.path).length,
      fresh: freshness(section, file),
      actions,
    });
    row.dataset.section = section;
    return row;
  }

  function sectionTitle(id, title, entries) {
    const node = el('div', 'section-title');
    node.append(el('span', null, title), el('span', 'count', entries.length));
    const all = entries.map(({ file }) => file).filter((file) => file.kind !== 'repository');
    const actions = el('span', 'section-actions');
    if (id === 'staged') actions.append(iconButton('minus', 'Unstage all', () => moveFiles(api.gitUnstage, all)));
    if (id === 'unstaged' && all.length) {
      actions.append(
        iconButton('undo', 'Discard all changes…', () => discard(all)),
        iconButton('plus', 'Stage all', () => moveFiles(api.gitStage, all)),
      );
    }
    node.append(actions);
    return node;
  }

  // -------------------------------------------------------------------------
  // Changes: the file being read

  function openFile(section, path) {
    const own = recall();
    if (diff.editing && (own.section !== section || own.path !== path)) {
      host.message('Finish or cancel your comment first.', 'warn');
      return;
    }
    Object.assign(own, { section, path });
    renderList();
    showDiff().catch(showError);
  }

  async function showDiff() {
    const { dir } = state;
    const own = recall();
    const entry = listed().find(({ section, file }) => section === own.section && file.path === own.path);
    if (!entry) {
      if (diff.editing) return;
      state.diffKey = null;
      diffHead.hidden = true;
      diff.clear(listed().length ? 'Pick a file to see its changes.' : '');
      return;
    }
    const { section, file } = entry;
    const source = sourceOf(entry);
    const same = `${section}:${file.path}`;
    const key = JSON.stringify([source, file, state.changes.commit]);
    if (key !== state.diffKey?.key) {
      const answer = await api.gitDiff(dir, source, file.path, file.oldPath);
      if (dir !== state.dir || own.section !== section || own.path !== file.path) return;
      const keepScroll = state.diffKey?.same === same;
      state.diffKey = { key, same };
      paintDiffHead(file);
      diff.show({ root: repoRoot(), scope: 'work', path: file.path, diff: answer }, { keepScroll });
    }
    // Seen only when it really was on screen.
    if (document.hasFocus() && !document.hidden && freshness(section, file)) {
      look(section, file);
      renderList();
    }
  }

  function paintDiffHead(file) {
    diffPath.textContent = file.oldPath ? `${file.oldPath} → ${file.path}` : file.path;
    diffPath.title = diffPath.textContent;
    diffHead.hidden = false;
  }

  // -------------------------------------------------------------------------
  // git actions

  /** Run something the user clicked. Only one at a time; errors stay until closed. */
  async function act(what, action, done) {
    if (state.acting || !state.dir) return false;
    const { dir } = state;
    state.acting = what;
    showError(null);
    paintCommitBox();
    let ok = false;
    try {
      const result = await action(dir);
      ok = true;
      const text = typeof done === 'function' ? done(result) : done;
      if (text) host.message(text, 'good');
    } catch (err) {
      if (dir === state.dir) showError(err);
      else host.message(errorText(err), 'bad');
    } finally {
      state.acting = null;
      paintCommitBox();
    }
    await refresh();
    host.gitChanged();
    return ok;
  }

  /** Stage or unstage. What the user has looked at stays looked at on the other side. */
  async function moveFiles(call, list) {
    const { staged, unstaged } = state.changes;
    const seen = new Set(
      [...staged.map((file) => ['staged', file]), ...unstaged.map((file) => ['unstaged', file])]
        .filter(([section, file]) => !freshness(section, file))
        .map(([, file]) => file.path),
    );
    // A rename is two paths to git: the old one goes along.
    const paths = [...new Set(list.flatMap((file) => (file.oldPath && file.kind === 'renamed' ? [file.oldPath, file.path] : [file.path])))];
    await act('Staging', async (dir) => {
      await call(dir, paths);
      state.carry = seen;
    });
    state.carry = null;
  }

  async function discard(list) {
    const fresh = list.filter((file) => file.kind === 'untracked');
    const names = list.slice(0, LISTED).map((file) => `  ${file.path}`);
    if (list.length > LISTED) names.push(`  … and ${list.length - LISTED} more`);
    const what = [
      list.length > fresh.length ? `Unstaged changes in ${plural(list.length - fresh.length, 'file')} are thrown away.` : '',
      fresh.length ? `${plural(fresh.length, 'new file')} ${fresh.length === 1 ? 'is' : 'are'} deleted.` : '',
    ];
    const ok = await confirmDialog({
      title: 'Discard changes',
      message: `${what.filter(Boolean).join(' ')} This can't be undone.\n\n${names.join('\n')}`,
      confirmLabel: 'Discard',
      danger: true,
    });
    if (!ok) return;
    const paths = list.map((file) => file.path);
    await act('Discarding', (dir) => api.gitDiscard(dir, paths), `Discarded changes in ${plural(list.length, 'file')}.`);
  }

  async function commit() {
    if (commitButton.disabled) return;
    const own = recall();
    const ok = await act('Committing', (dir) => api.gitCommit(dir, message.value), ({ id, subject }) => `Committed ${id}: ${subject}`);
    if (!ok) return;
    own.message = '';
    if (recall() === own) message.value = '';
    paintCommitBox();
  }

  function paintCommitBox() {
    const { changes, acting } = state;
    const staged = changes?.staged.length ?? 0;
    const conflicts = changes?.conflicted.length ?? 0;
    const text = message.value.trim();
    commitButton.textContent = acting === 'Committing' ? 'Committing…' : staged ? `Commit ${plural(staged, 'file')}` : 'Commit';
    commitButton.disabled = Boolean(acting) || !staged || !text || conflicts > 0;
    commitButton.title = conflicts
      ? 'Resolve the conflicts first'
      : !staged
        ? 'Stage the files to commit first, with + in the list'
        : text
          ? 'Commit the staged files (Ctrl+Enter)'
          : 'Write a commit message first';
    pullButton.textContent = acting === 'Pulling' ? 'Pulling…' : changes?.behind ? `Pull ${changes.behind}↓` : 'Pull';
    pullButton.disabled = Boolean(acting) || !changes?.hasUpstream;
    pullButton.title = changes?.hasUpstream
      ? 'Get new commits from the remote. Your branch only moves forward: nothing is merged or rebased.'
      : "This branch isn't on the remote yet";
    pushButton.textContent =
      acting === 'Pushing' ? 'Pushing…' : changes?.ahead ? `Push ${changes.ahead}↑` : changes && !changes.hasUpstream ? 'Push branch' : 'Push';
    pushButton.disabled = Boolean(acting) || !changes?.commit || !changes.branch || (changes.hasUpstream && !changes.ahead);
    pushButton.title = changes?.hasUpstream ? 'Send your commits to the remote (never forced)' : 'Put this branch on the remote';
    fetchButton.textContent = acting === 'Fetching' ? 'Fetching…' : 'Fetch';
    fetchButton.disabled = Boolean(acting) || !changes;
  }

  function paintCount() {
    const { conflicted, staged, unstaged } = state.changes;
    const count = new Set([...conflicted, ...staged, ...unstaged].map((file) => file.path)).size;
    tabs.changes.replaceChildren('Changes', ...(count ? [el('span', 'count', count)] : []));
  }

  // -------------------------------------------------------------------------
  // Comments

  function commentsChanged() {
    paintNotes();
    if (state.view === 'changes' && state.changes) renderList();
    if (state.view === 'history') history.refreshComments();
  }

  function paintNotes() {
    const count = repoRoot() && nothing.hidden ? store.list(repoRoot()).length : 0;
    notes.hidden = !count;
    notesCount.textContent = plural(count, 'comment');
  }

  async function copy(text, what) {
    if (await copyText(text)) host.message(`Copied ${what}.`, 'good');
    else host.message(`Couldn't copy ${what}.`, 'bad');
  }

  async function copyReview() {
    const comments = store.list(repoRoot());
    if (await copyText(reviewText(comments))) {
      host.message(`Copied ${plural(comments.length, 'comment')}. Paste them into your CLI with Ctrl+V.`, 'good');
      host.focusTerminal();
    } else {
      host.message("Couldn't copy the review.", 'bad');
    }
  }

  async function clearComments() {
    const count = store.list(repoRoot()).length;
    const ok = await confirmDialog({
      title: 'Delete comments',
      message: `Delete ${count === 1 ? 'your comment' : `all ${count} comments`} on this repository?`,
      confirmLabel: 'Delete',
      danger: true,
    });
    if (!ok) return;
    store.clear(repoRoot());
    diff.refreshComments();
    commentsChanged();
  }

  async function commentMenu() {
    const comments = store.list(repoRoot());
    const picked = await showMenu({
      anchor: notesCount,
      title: 'Comments',
      items: comments.map((comment) => ({
        label: `${comment.path.split('/').pop()}: ${comment.body.split('\n')[0].slice(0, 60)}`,
        detail: placeText(comment),
        value: comment,
      })),
    });
    if (!picked) return;
    if (picked.scope !== 'work') {
      setView('history');
      await history.goTo(picked);
      return;
    }
    if (state.view !== 'changes') setView('changes');
    const entry = listed().find(({ file }) => file.path === picked.path);
    if (!entry) {
      await openInFiles(picked.path, { line: picked.lines[0]?.new ?? null });
      return;
    }
    if (diff.editing) return;
    Object.assign(recall(), { section: entry.section, path: picked.path });
    await showDiff();
    diff.reveal(picked.id);
  }

  // -------------------------------------------------------------------------
  // Worktrees

  function renderWorktrees(worktrees) {
    const key = JSON.stringify(worktrees);
    if (key === JSON.stringify(state.worktrees)) return;
    state.worktrees = worktrees;
    renderWorktreeRows();
  }

  const renderWorktreeRows = steady(worktreeList, () => {
    worktreeList.replaceChildren(...(state.worktrees?.all ?? []).map(worktreeRow));
  });

  function worktreeRow(worktree) {
    const row = el('div', `worktree${worktree.current ? ' current' : ''}${worktree.missing ? ' missing' : ''}`);
    const svg = icon(worktree.branch ? 'branch' : 'commit', 'git-icon');
    const name = el('div', 'worktree-name');
    if (svg) name.append(svg);
    name.append(el('span', null, worktree.branch ?? `at ${worktree.commit}`));
    if (worktree.current) name.append(el('span', 'tag', 'this tab'));
    if (worktree.main) name.append(el('span', 'tag', 'repository'));
    const facts = [
      worktree.missing ? 'folder is gone' : worktree.changed ? plural(worktree.changed, 'change') : 'no changes',
      worktree.ahead ? `${worktree.ahead} to push` : '',
      worktree.behind ? `${worktree.behind} to pull` : '',
    ];
    const text = el('div', 'worktree-text');
    const path = el('div', 'worktree-path', worktree.path);
    path.title = worktree.path;
    text.append(name, path, el('div', 'worktree-facts', facts.filter(Boolean).join(' · ')));
    row.append(text);
    if (!worktree.missing) {
      const open = button('', 'Open…', 'Open a shell or a CLI in it', () =>
        Promise.resolve(host.openMenu(worktree.path, open)).catch(showError),
      );
      row.append(open);
    }
    if (!worktree.main && !worktree.current) {
      row.append(button('', 'Remove…', 'Delete its folder; the branch and its commits stay', () => removeWorktree(worktree)));
    }
    return row;
  }

  async function newWorktree() {
    if (!state.changes || !state.worktrees) return;
    const { dir } = state;
    let made = null;
    try {
      const bases = await api.gitBases(dir);
      const like = host.workspaceAt();
      const main = state.worktrees.all.find((one) => one.main)?.path ?? '';
      await worktreeDialog({
        current: state.changes.branch,
        branches: bases.all,
        folder: state.worktrees.folder,
        workspaceName: like ?? main.split(/[\\/]/).pop() ?? '',
        like: like !== null,
        save: async (values) => {
          made = await api.addWorktree(dir, { ...values, like });
        },
      });
    } catch (err) {
      showError(err);
    }
    if (!made) return;
    await host.workspacesChanged();
    await refresh();
    host.message(made.workspace ? `Saved workspace ${made.workspace} for the new worktree.` : 'The worktree is ready.', 'good');
    try {
      await host.openMenu(made.dir, newWorktreeButton);
    } catch (err) {
      showError(err);
    }
  }

  async function removeWorktree(worktree) {
    const open = host.sessionsIn(worktree.path);
    if (open) {
      host.message(`Close ${open === 1 ? 'the tab' : `the ${open} tabs`} open in it first.`, 'warn');
      return;
    }
    const ok = await confirmDialog({
      title: 'Remove worktree',
      message:
        `Delete the folder ${worktree.path}?\n\n` +
        `${worktree.branch ? `The branch ${worktree.branch} and its commits stay.` : 'Commits that are on no branch may be lost.'} ` +
        'Files git ignores (build output, .env) are deleted with the folder. Workspaces that point into it leave the list.',
      confirmLabel: 'Remove',
      danger: true,
    });
    if (!ok) return;
    const done = await act('Removing', (dir) => api.removeWorktree(dir, worktree.path), 'Removed the worktree.');
    if (done) await host.workspacesChanged();
  }

  // -------------------------------------------------------------------------

  const width = Number(saved(STORAGE.width));
  if (width >= MIN_WIDTH) applyWidth(width);
  paintViews();
  paintCommitBox();
  showNothing('Open a tab or select a workspace to see its changes.');

  return {
    get isOpen() {
      return state.open;
    },
    toggle: toggleGroup,
    /** Save what's open in Files; resolves to how many documents still aren't saved. */
    flush: () => filesView.flush(),
    setFontSize: (px) => filesView.setFontSize(px),
    documents: () => filesView.describe(),
    /** Open the panel on a view ('files', 'changes', 'history' or 'worktrees'). */
    show(view) {
      setView(view);
      toggle(true);
    },
    setDir,
    refresh,
    /** Open it if it was open when the window closed. */
    restore() {
      const view = saved(STORAGE.view);
      if (view in views) {
        state.view = view;
        if (view !== 'files') state.reviewView = view;
        paintViews();
      }
      if (saved(STORAGE.open) === 'true') toggle(true);
    },
  };
}
