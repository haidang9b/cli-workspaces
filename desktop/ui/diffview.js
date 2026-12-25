// One file's changes, line by line, with the review comments on them.
//
// Everything shown (paths, code, comments) is untrusted text and goes into the
// DOM through textContent only.

import { locate, placeText } from './comments.js';
import { icon } from './icons.js';
import { button, el } from './reviewparts.js';

const PAIR_LIMIT = 500; // longest line to compare inside, in characters

/**
 * The part of two versions of a line that differs: [start, endOfA, endOfB], or null
 * when they have too little in common for that to help.
 */
export function changedPart(a, b) {
  if (a === b || a.length > PAIR_LIMIT || b.length > PAIR_LIMIT) return null;
  const shortest = Math.min(a.length, b.length);
  let start = 0;
  while (start < shortest && a[start] === b[start]) start++;
  let tail = 0;
  while (tail < shortest - start && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
  // Never cut an emoji in half.
  const low = (text, at) => /[\uDC00-\uDFFF]/.test(text[at] ?? '');
  if (low(a, start) || low(b, start)) start--;
  if (tail && (low(a, a.length - tail) || low(b, b.length - tail))) tail--;
  const common = a.slice(0, start).trim().length + a.slice(a.length - tail).trim().length;
  if (common * 3 < Math.max(a.trim().length, b.trim().length)) return null;
  return [start, a.length - tail, b.length - tail];
}

/** For runs of removed lines followed by as many added ones: row index -> [start, end] that changed. */
function markPairs(rows) {
  const marks = new Map();
  for (let i = 0; i < rows.length; ) {
    if (rows[i].kind !== 'removed') {
      i++;
      continue;
    }
    const first = i;
    while (rows[i]?.kind === 'removed') i++;
    const count = i - first;
    let added = 0;
    while (rows[i + added]?.kind === 'added') added++;
    if (added !== count) continue;
    for (let n = 0; n < count; n++) {
      const part = changedPart(rows[first + n].text, rows[i + n].text);
      if (!part) continue;
      marks.set(first + n, [part[0], part[1]]);
      marks.set(i + n, [part[0], part[2]]);
    }
  }
  return marks;
}

export class DiffView {
  #store;
  #onComments;
  #shown = null; // { root, scope, path, diff, parts, onPart, onConflict }
  #waiting = null; // what to show once the comment being written is done
  #rows = []; // every line of the diff, plus its hunk
  #nodes = []; // its element
  #editor = null; // { box, area, start, end, id }
  #drag = null; // { from, to } while choosing lines in the gutter
  #cursor = -1; // the line the keyboard is on

  /** `store`: a CommentStore. `onComments()` is called after every change to the comments. */
  constructor({ store, onComments }) {
    this.#store = store;
    this.#onComments = onComments;
    this.element = el('div', 'diff-view');
    this.element.tabIndex = 0;
    this.element.setAttribute('role', 'region');
    this.element.setAttribute('aria-label', 'Changes in the file. Arrow keys move, C comments on a line.');
    this.element.addEventListener('mousedown', (event) => this.#onMouseDown(event));
    this.element.addEventListener('mouseover', (event) => this.#onMouseOver(event));
    this.element.addEventListener('keydown', (event) => this.#onKeyDown(event));
    window.addEventListener('mouseup', () => this.#onMouseUp());
  }

  /** True while a comment is being written: the diff then stays as it is. */
  get editing() {
    return this.#editor !== null;
  }

  /** Show a short text instead of a diff. */
  clear(text = '') {
    this.#closeEditor(false);
    this.#shown = null;
    this.#waiting = null;
    this.#rows = [];
    this.#nodes = [];
    this.element.replaceChildren(el('p', 'review-empty', text));
  }

  /**
   * `shown`: { root, scope, path, diff }, and what can be done with it:
   *   parts: [{ action, label, title }], for a block or the chosen lines
   *   onPart(action, part): part is what api.gitApplyPart wants
   *   onConflict(line, keep): settle the conflict whose <<<<<<< is on `line`
   * `keepScroll`: the same file, changed; stay where the user is reading.
   */
  show(shown, { keepScroll = false } = {}) {
    if (this.#editor) {
      if (this.#shown && shown.path === this.#shown.path && shown.scope === this.#shown.scope) {
        this.#waiting = shown;
        this.#editor.note.hidden = false;
        return;
      }
      this.#closeEditor(false);
    }
    this.#waiting = null;
    this.#shown = shown;
    const top = this.element.scrollTop;
    this.#render();
    this.element.scrollTop = keepScroll ? top : 0;
  }

  /** Comment on the file as a whole. */
  commentOnFile() {
    if (this.#shown) this.#openEditor(-1, -1);
  }

  /** Draw the comments again after they changed elsewhere. */
  refreshComments() {
    if (this.#shown && !this.#editor) this.#renderComments();
  }

  /** Scroll to a comment and flash it. */
  reveal(id) {
    const card = this.element.querySelector(`.comment[data-id="${Number(id)}"]`);
    if (!card) return;
    card.scrollIntoView({ block: 'center' });
    card.classList.remove('flash');
    requestAnimationFrame(() => card.classList.add('flash'));
  }

  // ---- drawing

  #render() {
    const { diff } = this.#shown;
    this.#rows = [];
    this.#nodes = [];
    this.#cursor = -1;
    diff.hunks.forEach((hunk, index) => {
      for (const line of hunk.lines) this.#rows.push({ ...line, hunk: index });
    });
    const marks = markPairs(this.#rows);
    // CR LF is only worth showing where a change adds or drops it.
    const edited = this.#rows.filter((row) => row.kind === 'added' || row.kind === 'removed');
    const showCr = edited.some((row) => row.cr) && edited.some((row) => !row.cr);

    const parts = [el('div', 'comments-top')];
    for (const note of diff.notes) parts.push(el('p', 'diff-note', note));
    if (diff.binary) parts.push(el('p', 'diff-note', 'A binary file: there are no lines to show.'));
    let at = 0;
    for (const hunk of diff.hunks) {
      const box = el('div', 'hunk');
      const first = hunk.lines.find((line) => line.kind !== 'note');
      const start = first?.new ?? first?.old;
      const heading = el('div', 'hunk-head');
      heading.append(el('span', 'hunk-line', start ? `Line ${start}` : ''), el('span', 'hunk-heading', hunk.heading));
      const index = diff.hunks.indexOf(hunk);
      heading.append(...this.#partButtons('these changes', () => ({ key: diff.key, hunk: index, lines: null })));
      box.append(heading);
      for (const line of hunk.lines) {
        const node = this.#lineNode(line, at, marks.get(at), showCr);
        this.#nodes.push(node);
        if (line.new && this.#shown.onConflict && /^<{7}( |$)/.test(line.text)) box.append(this.#conflictBar(line.new));
        box.append(node);
        at++;
      }
      parts.push(box);
    }
    if (diff.truncated) {
      parts.push(el('p', 'diff-note', 'This is only the first part: the file has too many changes to show them all.'));
    }
    if (!diff.hunks.length && !diff.notes.length && !diff.binary) {
      parts.push(el('p', 'review-empty', 'No changes in this file anymore.'));
    }
    this.element.replaceChildren(...parts);
    this.#renderComments();
  }

  /** Buttons for what can be done with a part of the changes. `part()`: which, when one is clicked. */
  #partButtons(what, part) {
    const { parts = [], onPart } = this.#shown;
    return parts.map(({ action, label, title }) =>
      button('link-button hunk-action', label, `${title} ${what}`, () => {
        const chosen = part();
        // A comment being written on these lines isn't lost.
        if (this.#editor) this.#closeEditor(Boolean(this.#editor.area.value.trim()));
        onPart(action, chosen);
      }),
    );
  }

  #conflictBar(line) {
    const bar = el('div', 'conflict-bar');
    const add = (keep, label, title) =>
      bar.append(button('link-button', label, title, () => this.#shown.onConflict(line, keep)));
    add('current', 'Accept current', 'Keep the lines that were here: between <<<<<<< and =======');
    add('incoming', 'Accept incoming', 'Keep the lines that are being brought in: between ======= and >>>>>>>');
    add('both', 'Accept both', 'Keep both, the current lines first');
    return bar;
  }

  #lineNode(line, index, mark, showCr) {
    const node = el('div', `diff-line ${line.kind}`);
    if (line.kind === 'note') {
      node.append(el('span', 'diff-code', line.text));
      return node;
    }
    node.dataset.index = String(index);
    // The numbers are drawn by CSS, so they're not part of what a selection copies.
    const gutter = el('span', 'diff-gutter');
    gutter.title = 'Click to comment on this line; drag for several';
    const [older, newer] = [el('span', 'diff-number'), el('span', 'diff-number')];
    older.dataset.n = line.old ?? '';
    newer.dataset.n = line.new ?? '';
    const plus = el('span', 'diff-plus');
    const svg = icon('comment', 'diff-plus-svg');
    if (svg) plus.append(svg);
    gutter.append(older, newer, plus);
    const code = el('span', 'diff-code');
    if (mark && mark[1] > mark[0]) {
      code.append(line.text.slice(0, mark[0]), el('mark', null, line.text.slice(...mark)), line.text.slice(mark[1]));
    } else {
      code.textContent = line.text;
    }
    if (showCr && line.cr) {
      const cr = el('span', 'diff-cr', 'CR');
      cr.title = 'This line ends in CR LF (Windows)';
      code.append(cr);
    }
    node.append(gutter, code);
    return node;
  }

  #renderComments() {
    const { root, scope, path } = this.#shown;
    for (const card of this.element.querySelectorAll('.comment')) card.remove();
    for (const node of this.#nodes) node.classList.remove('commented');
    const top = this.element.querySelector('.comments-top');
    if (!top) return;
    for (const comment of this.#store.forFile(root, scope, path)) {
      const place = locate(comment, this.#rows);
      if (!place) {
        // One made in Files is about the file: its lines needn't be among the changes.
        top.append(this.#card(comment, comment.lines.length > 0 && !comment.whole));
        continue;
      }
      const lines = this.#rows.slice(place.start, place.end + 1).map(plainLine);
      if (JSON.stringify(lines) !== JSON.stringify(comment.lines)) this.#store.update(root, comment.id, { lines });
      for (let i = place.start; i <= place.end; i++) this.#nodes[i].classList.add('commented');
      this.#after(place.end, this.#card({ ...comment, lines }, false));
    }
  }

  /** Put `node` below line `index` and what's already there. */
  #after(index, node) {
    let last = this.#nodes[index];
    while (last.nextElementSibling?.matches('.comment, .comment-editor')) last = last.nextElementSibling;
    last.after(node);
  }

  #card(comment, outdated) {
    const { root } = this.#shown;
    const card = el('div', outdated ? 'comment outdated' : 'comment');
    card.dataset.id = String(comment.id);
    const head = el('div', 'comment-head');
    head.append(el('span', 'comment-place', placeText(comment)));
    if (outdated) {
      const mark = el('span', 'comment-outdated', 'these lines changed');
      mark.title = 'The lines this is about are not in the changes anymore. It may be done.';
      head.append(mark);
    }
    head.append(
      button('link-button', 'Edit', 'Change this comment', () => this.#editComment(comment, card)),
      button('link-button', 'Delete', 'Delete this comment', () => {
        this.#store.remove(root, comment.id);
        this.refreshComments();
        this.#onComments();
      }),
    );
    card.append(head);
    if (outdated) {
      const quote = el('pre', 'comment-quote', comment.lines.slice(0, 4).map((line) => line.text).join('\n'));
      card.append(quote);
    }
    card.append(el('div', 'comment-body', comment.body));
    return card;
  }

  // ---- writing a comment

  #editComment(comment, card) {
    const place = locate(comment, this.#rows);
    if (!this.#openEditor(place?.start ?? -1, place?.end ?? -1, comment)) return;
    card.hidden = true;
  }

  /** Lines start..end, or -1 for the whole file. False when another comment is being written. */
  #openEditor(start, end, comment = null) {
    if (this.#editor) {
      if (this.#editor.area.value.trim()) {
        this.#editor.area.focus();
        return false;
      }
      this.#closeEditor(false);
    }
    const lines = start < 0 ? (comment?.lines ?? []) : this.#rows.slice(start, end + 1).map(plainLine);
    const box = el('div', 'comment-editor');
    const area = el('textarea', 'text-input');
    area.rows = 3;
    area.placeholder = `Comment on ${placeText({ lines })}`;
    area.setAttribute('aria-label', area.placeholder);
    area.value = comment?.body ?? '';
    const note = el('p', 'comment-note', 'The file changed meanwhile. The new version shows when you finish.');
    note.hidden = true;
    const actions = el('div', 'comment-actions');
    const cancel = button('', 'Cancel', 'Esc', () => this.#closeEditor(false));
    const save = button('primary', comment ? 'Save' : 'Add comment', 'Ctrl+Enter', () => this.#closeEditor(true));
    if (start >= 0) {
      const { hunk } = this.#rows[start];
      const first = this.#rows.findIndex((row) => row.hunk === hunk);
      const chosen = this.#rows.slice(start, end + 1);
      // Only where something changed is there anything to stage.
      if (chosen.some((row) => row.kind === 'added' || row.kind === 'removed')) {
        const part = { key: this.#shown.diff.key, hunk, lines: [start - first, end - first] };
        actions.append(...this.#partButtons(start === end ? 'this line' : 'these lines', () => part), el('span', 'spacer'));
      }
    }
    actions.append(cancel, save);
    box.append(area, note, actions);
    this.#editor = { box, area, note, lines, id: comment?.id ?? null };
    for (let i = Math.max(start, 0); start >= 0 && i <= end; i++) this.#nodes[i].classList.add('choosing');
    if (start < 0) this.element.querySelector('.comments-top').prepend(box);
    else this.#after(end, box);
    area.addEventListener('keydown', (event) => {
      if (event.isComposing) return;
      if (event.key === 'Escape') this.#closeEditor(false);
      else if (event.key === 'Enter' && event.ctrlKey) this.#closeEditor(true);
      else {
        event.stopPropagation(); // typing isn't moving between lines
        return;
      }
      event.preventDefault();
      event.stopPropagation();
    });
    area.focus();
    box.scrollIntoView({ block: 'nearest' });
    return true;
  }

  #closeEditor(save) {
    if (!this.#editor) return;
    const { box, area, lines, id } = this.#editor;
    const body = area.value.trim();
    if (save && !body) {
      area.focus();
      return;
    }
    this.#editor = null;
    const hadFocus = box.contains(document.activeElement);
    box.remove();
    for (const node of this.#nodes) node.classList.remove('choosing');
    const { root, scope, path } = this.#shown;
    if (save && id === null) this.#store.add(root, { scope, path, lines, body });
    else if (save) this.#store.update(root, id, { body });
    if (this.#waiting) this.show(this.#waiting, { keepScroll: true });
    else this.#renderComments();
    if (hadFocus) this.element.focus({ preventScroll: true });
    if (save) this.#onComments();
  }

  // ---- choosing lines

  #indexAt(target) {
    const node = target instanceof Element ? target.closest('.diff-line[data-index]') : null;
    return node ? Number(node.dataset.index) : -1;
  }

  #onMouseDown(event) {
    if (event.button !== 0 || !(event.target instanceof Element) || !event.target.closest('.diff-gutter')) return;
    const index = this.#indexAt(event.target);
    if (index < 0) return;
    event.preventDefault(); // no text selection while dragging
    this.#drag = { from: index, to: index };
    this.#paintDrag();
  }

  #onMouseOver(event) {
    if (!this.#drag) return;
    const index = this.#indexAt(event.target);
    // A comment is about lines that follow each other: one hunk.
    if (index < 0 || this.#rows[index].hunk !== this.#rows[this.#drag.from].hunk) return;
    this.#drag.to = index;
    this.#paintDrag();
  }

  #onMouseUp() {
    if (!this.#drag) return;
    const { from, to } = this.#drag;
    this.#drag = null;
    this.#paintDrag();
    const [start, end] = [Math.min(from, to), Math.max(from, to)];
    this.#cursor = end;
    this.#openEditor(start, end);
  }

  #paintDrag() {
    const [low, high] = this.#drag
      ? [Math.min(this.#drag.from, this.#drag.to), Math.max(this.#drag.from, this.#drag.to)]
      : [0, -1];
    this.#nodes.forEach((node, i) => node.classList.toggle('dragging', i >= low && i <= high));
  }

  #onKeyDown(event) {
    if (event.target !== this.element || event.ctrlKey || event.altKey || event.metaKey) return;
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step) {
      let next = this.#cursor + step;
      while (this.#rows[next]?.kind === 'note') next += step;
      if (this.#cursor < 0) next = this.#rows.findIndex((row) => row.kind === 'added' || row.kind === 'removed');
      if (!this.#rows[next]) return;
      this.#nodes[this.#cursor]?.classList.remove('cursor');
      this.#cursor = next;
      this.#nodes[next].classList.add('cursor');
      this.#nodes[next].scrollIntoView({ block: 'nearest' });
    } else if (event.key.toLowerCase() === 'c' && this.#cursor >= 0) {
      this.#openEditor(this.#cursor, this.#cursor);
    } else {
      return;
    }
    event.preventDefault();
  }
}

/** Just what a comment keeps of a line. */
function plainLine({ kind, old, new: newer, text }) {
  return { kind, old, new: newer, text };
}
