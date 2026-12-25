// The History view of the review panel: the commit graph, and the commit you
// pick with its message, files and changes. Read-only.

import { DiffView } from './diffview.js';
import { button, el, fileRow, listKeys, plural, steady } from './reviewparts.js';

const PAGE = 200; // commits loaded at a time
const ROW = 26; // px; the graph's rows and the list's rows are the same height
const LANE = 12; // px between lanes
const MAX_LANES = 14; // the graph is cut there
const COLORS = ['#2dd4bf', '#38bdf8', '#f59e0b', '#a78bfa', '#f472b6', '#84cc16', '#fb7185', '#facc15'];
const SVG = 'http://www.w3.org/2000/svg';

const colorOf = (n) => COLORS[n % COLORS.length];
const laneX = (lane) => lane * LANE + LANE / 2 + 2;

function svgNode(tag, attributes) {
  const node = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, String(value));
  return node;
}

/** One row of the graph: the lines through it, and the commit's dot. */
export function graphNode(graph, lanes, { head = false, pending = false } = {}) {
  const width = Math.min(lanes, MAX_LANES) * LANE + 6;
  const middle = ROW / 2;
  const svg = svgNode('svg', { class: 'graph', width, height: ROW, viewBox: `0 0 ${width} ${ROW}`, 'aria-hidden': 'true' });
  const line = ({ from, to, color }, top, bottom) => {
    const [a, b] = [laneX(from), laneX(to)];
    const bend = (top + bottom) / 2;
    const d = a === b ? `M${a} ${top}V${bottom}` : `M${a} ${top}C${a} ${bend} ${b} ${bend} ${b} ${bottom}`;
    svg.append(svgNode('path', { d, stroke: colorOf(color), ...(pending ? { 'stroke-dasharray': '2 3' } : {}) }));
  };
  for (const edge of graph.up) line(edge, 0, middle);
  for (const edge of graph.down) line(edge, middle, ROW);
  const color = colorOf(graph.color);
  const dot = { cx: laneX(graph.lane), cy: middle, stroke: color };
  svg.append(
    svgNode('circle', pending || head ? { ...dot, r: 4, class: 'graph-ring' } : { ...dot, r: 3.5, fill: color }),
  );
  return svg;
}

/** "5m", "3h", "2d", or the date for anything older than a month. */
export function shortAge(seconds, now = Date.now() / 1000) {
  const age = Math.max(0, now - seconds);
  if (age < 60) return 'now';
  if (age < 3600) return `${Math.floor(age / 60)}m`;
  if (age < 86400) return `${Math.floor(age / 3600)}h`;
  if (age < 30 * 86400) return `${Math.floor(age / 86400)}d`;
  return new Date(seconds * 1000).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
}

const fullTime = (seconds) => new Date(seconds * 1000).toLocaleString();

export class HistoryView {
  #api;
  #store;
  #host;
  #diff;
  #paintList; // #render, when no click would get lost
  #dir = null;
  #root = null;
  #all = false;
  #limit = PAGE;
  #history = null;
  #selected = null; // commit id
  #detail = null;
  #file = null; // path
  #seq = 0;

  /** `host`: { showPending(), showError(err), copy(text, what), onComments(), commitMenu(commit, anchor) } */
  constructor({ api, store, host }) {
    this.#api = api;
    this.#store = store;
    this.#host = host;
    this.#diff = new DiffView({ store, onComments: () => host.onComments() });

    this.element = el('div', 'review-view history-view');
    const bar = el('div', 'review-bar');
    this.branchButton = button('segment', 'This branch', 'Commits of the branch that is checked out', () => this.#setAll(false));
    this.allButton = button('segment', 'All branches', 'Commits of every branch, remote branch and tag', () => this.#setAll(true));
    const segments = el('div', 'segments');
    segments.append(this.branchButton, this.allButton);
    this.summary = el('span', 'review-summary');
    bar.append(segments, this.summary);

    this.list = el('div', 'commit-list');
    this.list.tabIndex = 0;
    this.list.setAttribute('role', 'listbox');
    this.list.setAttribute('aria-label', 'Commits');
    this.list.addEventListener('click', (event) => {
      const row = event.target instanceof Element ? event.target.closest('.commit-row') : null;
      if (row) this.#select(row.dataset.id);
    });
    this.list.addEventListener('contextmenu', (event) => {
      const row = event.target instanceof Element ? event.target.closest('.commit-row') : null;
      event.preventDefault();
      if (row?.dataset.id) this.#menu(row.dataset.id, { x: event.clientX, y: event.clientY });
    });
    listKeys(this.list, '.commit-row', (row) => this.#select(row.dataset.id));
    this.#paintList = steady(this.list, () => this.#render());

    this.side = el('div', 'commit-detail');
    this.side.append(el('p', 'review-empty', 'Pick a commit to see what it changed.'));
    const split = el('div', 'review-split');
    split.append(this.list, this.side);
    this.element.append(bar, split);
    this.#paintSegments();
  }

  get editing() {
    return this.#diff.editing;
  }

  /** Another folder: start over. */
  setDir(dir) {
    if (dir === this.#dir) return;
    this.#dir = dir;
    this.#history = null;
    this.#limit = PAGE;
    this.#selected = null;
    this.#detail = null;
    this.#file = null;
    this.#seq++;
    this.list.replaceChildren();
    this.summary.textContent = '';
    this.side.replaceChildren(el('p', 'review-empty', 'Pick a commit to see what it changed.'));
  }

  #setAll(all) {
    if (this.#all === all) return;
    this.#all = all;
    this.#limit = PAGE;
    this.#history = null;
    this.#paintSegments();
    this.refresh(this.#root).catch((err) => this.#host.showError(err));
  }

  #paintSegments() {
    this.branchButton.setAttribute('aria-pressed', String(!this.#all));
    this.allButton.setAttribute('aria-pressed', String(this.#all));
  }

  /** Ask for news. The backend answers null when nothing changed. */
  async refresh(root) {
    this.#root = root;
    const [dir, all, limit] = [this.#dir, this.#all, this.#limit];
    const news = await this.#api.gitHistory(dir, all, limit, this.#history?.key ?? null);
    if (!news || dir !== this.#dir || all !== this.#all || limit !== this.#limit) return;
    this.#history = news;
    this.#paintList();
  }

  #render() {
    if (!this.#history) return; // another folder meanwhile
    const { commits, lanes, more, changed } = this.#history;
    const top = this.list.scrollTop;
    const count = commits.filter((commit) => commit.id).length;
    this.summary.textContent = `${count}${more ? '+' : ''} ${count === 1 && !more ? 'commit' : 'commits'}`;
    const rows = commits.map((commit) => (commit.id ? this.#commitRow(commit, lanes) : this.#pendingRow(commit, lanes, changed)));
    if (more) {
      rows.push(
        button('load-more', 'Load older commits', null, () => {
          this.#limit += PAGE;
          this.refresh(this.#root).catch((err) => this.#host.showError(err));
        }),
      );
    }
    if (!commits.length) rows.push(el('p', 'review-empty', 'No commits yet.'));
    this.list.replaceChildren(...rows);
    this.list.scrollTop = top;
  }

  #row(commit, lanes, options) {
    const row = el('div', 'commit-row');
    row.dataset.id = commit.id;
    row.setAttribute('role', 'option');
    row.setAttribute('aria-selected', String(commit.id === this.#selected));
    row.append(graphNode(commit.graph, lanes, options));
    return row;
  }

  #commitRow(commit, lanes) {
    const head = commit.refs.some((ref) => ref.current);
    const row = this.#row(commit, lanes, { head });
    for (const ref of commit.refs) {
      const badge = el('span', `ref ref-${ref.kind}${ref.current ? ' current' : ''}`, ref.name);
      badge.title = { branch: 'Branch', remote: 'Remote branch', tag: 'Tag', head: 'Checked out, on no branch' }[ref.kind];
      if (ref.current && ref.kind === 'branch') badge.title = 'The branch that is checked out';
      badge.title += ` ${ref.name}`;
      if (ref.kind === 'branch') badge.style.setProperty('--ref-color', colorOf(commit.graph.color));
      row.append(badge);
    }
    row.append(
      el('span', 'commit-subject', commit.subject || '(no message)'),
      el('span', 'commit-author', commit.author),
      el('span', 'commit-age', shortAge(commit.time)),
      el('span', 'commit-id', commit.id.slice(0, 7)),
    );
    row.title = `${commit.subject}\n${commit.author}, ${fullTime(commit.time)}`;
    return row;
  }

  #pendingRow(commit, lanes, changed) {
    const row = this.#row(commit, lanes, { pending: true });
    row.classList.add('pending');
    row.append(el('span', 'commit-subject', `Not committed yet: ${plural(changed, 'changed file')}`));
    row.title = 'Show them in the Changes view';
    return row;
  }

  /** What can be done with a commit: check it out, branch, tag, cherry-pick, revert. */
  #menu(id, anchor) {
    const refs = this.#history?.commits.find((commit) => commit.id === id)?.refs ?? [];
    this.#host.commitMenu({ id, refs }, anchor).catch((err) => this.#host.showError(err));
  }

  async #select(id) {
    if (!id) {
      this.#host.showPending();
      return;
    }
    if (this.#diff.editing && id !== this.#selected) return; // finish the comment first
    this.#selected = id;
    this.#file = null;
    for (const row of this.list.querySelectorAll('.commit-row')) {
      row.setAttribute('aria-selected', String(row.dataset.id === id));
    }
    const seq = ++this.#seq;
    try {
      const detail = await this.#api.gitCommitDetail(this.#dir, id);
      if (seq !== this.#seq) return;
      this.#detail = detail;
      this.#renderDetail();
      if (detail.files.length) await this.#showFile(detail.files[0].path);
    } catch (err) {
      if (seq === this.#seq) this.#host.showError(err);
    }
  }

  /** Show a comment made on a commit. */
  async goTo(comment) {
    await this.#select(comment.scope);
    if (this.#detail?.id !== comment.scope || comment.path === null) return;
    await this.#showFile(comment.path);
    this.#diff.reveal(comment.id);
  }

  refreshComments() {
    this.#diff.refreshComments();
    this.#paintFiles();
  }

  #renderDetail() {
    const { id, author, committer, time, message, parents, files } = this.#detail;
    const head = el('div', 'detail-head');
    const [subject, ...rest] = message.split('\n');
    head.append(el('h3', 'detail-subject', subject || '(no message)'));
    const body = rest.join('\n').trim();
    if (body) head.append(el('div', 'detail-body', body));
    const meta = el('div', 'detail-meta');
    const by = committer && committer !== author ? `${author}, committed by ${committer}` : author;
    meta.append(
      el('span', null, `${by}, ${fullTime(time)}`),
      button('link-button mono', id.slice(0, 10), `Copy the commit id\n${id}`, () => this.#host.copy(id, 'the commit id')),
    );
    const actions = button('link-button commit-more', 'Actions…', 'Check out, branch, tag, cherry-pick or revert this commit', () =>
      this.#menu(id, actions),
    );
    meta.append(actions);
    head.append(meta);
    if (parents.length > 1) {
      head.append(el('div', 'detail-meta', `A merge: what it brought into ${parents[0].slice(0, 7)}`));
    }
    this.files = el('div', 'file-list');
    this.files.tabIndex = 0;
    this.files.setAttribute('role', 'listbox');
    this.files.setAttribute('aria-label', 'Files of the commit');
    this.files.addEventListener('click', (event) => {
      const row = event.target instanceof Element ? event.target.closest('.file-row') : null;
      if (row) this.#showFile(row.dataset.path).catch((err) => this.#host.showError(err));
    });
    listKeys(this.files, '.file-row', (row) => this.#showFile(row.dataset.path).catch((err) => this.#host.showError(err)));
    this.#diff.clear(files.length ? '' : 'This commit changed no files.');
    this.side.replaceChildren(head, el('div', 'section-title', plural(files.length, 'file')), this.files, this.#diff.element);
    this.side.scrollTop = 0;
    this.#paintFiles();
  }

  #paintFiles() {
    if (!this.#detail || !this.files) return;
    const { id, files } = this.#detail;
    this.files.replaceChildren(
      ...files.map((file) =>
        fileRow(file, {
          selected: file.path === this.#file,
          comments: this.#store.forFile(this.#root, id, file.path).length,
        }),
      ),
    );
  }

  async #showFile(path) {
    if (this.#diff.editing && path !== this.#file) return;
    const file = this.#detail?.files.find((one) => one.path === path);
    if (!file) return;
    const { id } = this.#detail;
    this.#file = path;
    this.#paintFiles();
    const diff = await this.#api.gitDiff(this.#dir, { kind: 'commit', id }, path, file.oldPath);
    if (this.#detail?.id !== id || this.#file !== path) return;
    this.#diff.show({ root: this.#root, scope: id, path, diff });
  }
}
