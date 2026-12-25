// The find bar of one terminal (Ctrl+Shift+F): it finds in what the terminal still has, marks the matches, says which
// one of how many, and goes from one to the next. Spec: specs/terminal-find/spec.md.
//
// Hard rule (CLAUDE.md): nothing here writes to a session. The bar has a field of its own, and what is typed in it is
// kept nowhere. The output is untrusted text: it's searched, and never put into the page.

import { spendKey } from './dialogs.js';
import { icon } from './icons.js';
import { button, el } from './reviewparts.js';

const MOST = 1000; // matches that are marked and counted
const LOOK_AGAIN_MS = 250; // while output comes in: at most this often
// Both colors of a mark are ours, so it reads the same on any text, theme and window that is see-through.
const MARK = { background: '#6b4f10', text: '#ffffff' };
const STANDS_ON = { background: '#f59e0b', text: '#16181d', line: '#ffffff' };

export class FindBar {
  /**
   * @param {object} options
   * @param {object} options.term      an xterm.js Terminal that is open
   * @param {HTMLElement} options.host what the bar lies over: the element around the terminal, which it is positioned in
   * @param {() => void} options.onClose  the user closed it: the keyboard should go back to the terminal
   */
  constructor({ term, host, onClose }) {
    this._host = host;
    this._onClose = onClose;
    this._changed = false; // since the matches were marked and counted
    this._timer = 0;
    this._searched = new SearchedTerminal(term, (mark) => this._makeWay(mark));
    this._addon = new globalThis.SearchAddon.SearchAddon({ highlightLimit: MOST });
    this._addon.activate(this._searched);
    this._addon.onDidChangeResults(({ resultIndex, resultCount }) => this._count(resultIndex, resultCount));
    this._build();
    host.append(this._bar);
    this._listeners = [
      term.onWriteParsed(() => this._lookAgainSoon()),
      term.onResize(() => this._lookAgainSoon()),
      // A program that takes the whole screen starts or ends: these are other lines.
      term.buffer.onBufferChange(() => {
        this._searched.clearSelection();
        this._addon.clearDecorations();
        this._lookAgainSoon();
      }),
    ];
    this._search();
  }

  /** Whether what is typed now goes into the bar. */
  get hasKeyboard() {
    return this._bar.contains(document.activeElement);
  }

  focus() {
    this._input.focus({ preventScroll: true });
    this._input.select();
  }

  /** Mark and count again if the output changed, unless nobody sees it. Call it when the terminal shows again. */
  lookAgain() {
    clearTimeout(this._timer);
    this._timer = 0;
    if (this._changed && this._host.clientWidth) this._search({ still: true });
  }

  dispose() {
    clearTimeout(this._timer);
    for (const listener of this._listeners) listener.dispose();
    this._addon.dispose();
    this._searched.clearSelection();
    this._bar.remove();
  }

  _build() {
    const input = el('input', 'text-input find-text');
    input.type = 'text';
    input.placeholder = 'Find in the output';
    input.spellcheck = false;
    input.autocomplete = 'off';
    input.setAttribute('aria-label', 'Find in the output');
    input.addEventListener('input', () => this._search());
    this._input = input;
    this._said = el('span', 'find-count');
    this._said.setAttribute('role', 'status');
    this._case = button('segment find-option', 'Aa', 'Match case', () => {
      this._case.setAttribute('aria-pressed', String(!this._matchCase));
      this._search();
    });
    this._case.setAttribute('aria-pressed', 'false');
    this._next = tool('chevron', 'find-next', 'Next match (Enter)', () => this._step(true));
    this._previous = tool('chevron', 'find-previous', 'Previous match (Shift+Enter)', () => this._step(false));

    this._bar = el('div', 'find-bar');
    this._bar.setAttribute('role', 'search');
    this._bar.append(input, this._said, this._case, this._previous, this._next, tool('close', '', 'Close (Esc)', () => this._close()));
    this._bar.addEventListener('keydown', (event) => this._onKey(event));
    // A click on a button leaves the keyboard where it is.
    this._bar.addEventListener('mousedown', (event) => event.target !== input && event.preventDefault());
  }

  get _matchCase() {
    return this._case.getAttribute('aria-pressed') === 'true';
  }

  _onKey(event) {
    if (event.isComposing || event.keyCode === 229) return; // still choosing a character
    if (event.altKey || event.metaKey) return;
    if (event.ctrlKey) {
      if (event.key !== 'f') return;
      this.focus(); // or the browser would open a find bar of its own
    } else if (event.key === 'Escape') this._close();
    else if (event.key === 'Enter' && event.target === this._input) this._step(!event.shiftKey);
    else return;
    event.preventDefault();
  }

  _close() {
    spendKey(); // Esc held down would go on to the program, which takes it for a no
    this.dispose();
    this._onClose();
  }

  _options() {
    return {
      caseSensitive: this._matchCase,
      decorations: {
        matchBackground: MARK.background,
        activeMatchBackground: STANDS_ON.background,
        activeMatchBorder: STANDS_ON.line,
      },
    };
  }

  _lookAgainSoon() {
    this._changed = true;
    if (!this._timer) this._timer = setTimeout(() => this.lookAgain(), LOOK_AGAIN_MS);
  }

  /**
   * Mark and count what the field says. The bar stays on its match if that still is one, else it goes to the nearest
   * one above: at first the last one on the screen, or before it. `still`: without scrolling there.
   */
  _search({ still = false } = {}) {
    this._changed = false;
    this._searched.outputChanged();
    this._addon.clearDecorations(); // or it would go on to another match, instead of looking whether this still is one
    const text = this._input.value;
    if (!text) {
      this._searched.clearSelection();
      this._count(-1, null);
      return;
    }
    this._searched.still = still;
    this._searched.startOnScreen();
    this._addon.findPrevious(text, this._options());
    this._searched.still = false;
  }

  _step(forward) {
    const text = this._input.value;
    if (!text) return;
    if (this._changed) this._search({ still: true }); // or it would count with lines that have moved
    if (forward) this._addon.findNext(text, this._options());
    else this._addon.findPrevious(text, this._options());
  }

  /** The bar lies over the output: to the bottom with it when the match it stands on, `mark`, would be under it. */
  _makeWay(mark) {
    const { top, right } = mark.getBoundingClientRect();
    const { left, height } = this._bar.getBoundingClientRect();
    this._bar.classList.toggle('low', right > left && top < this._host.getBoundingClientRect().top + height);
  }

  /** Say that the bar stands on match `index` (from 0) of `count`; `count` null: nothing to find. */
  _count(index, count) {
    const all = count >= MOST ? `${MOST}+` : count;
    this._said.textContent = count === null ? '' : !count ? 'No results' : index < 0 ? all : `${index + 1} of ${all}`;
    this._bar.classList.toggle('none', count === 0);
    this._next.disabled = this._previous.disabled = !count;
  }
}

/**
 * The terminal as the search addon sees it. The addon keeps its place in the terminal's selection, but that is the
 * user's: Ctrl+C would copy a match instead of stopping the program, and what they selected would be gone at the next
 * line of output. So its place is kept here, at a marker, which moves along when old lines go. By itself the addon
 * also looks again only once the output has been quiet for a while, which a busy program never is. `FindBar` does that.
 */
class SearchedTerminal {
  /** `onStandsOn(mark)`: the match the addon stands on was drawn, as the element `mark`. */
  constructor(term, onStandsOn) {
    this._term = term;
    this._onStandsOn = onStandsOn;
    this._place = null; // { marker, col, size }
    this._forget = new Set(); // what drops the lines the addon has read
    /** Don't scroll to a match. */
    this.still = false;
    const never = () => ({ dispose() {} });
    this.onWriteParsed = never;
    this.onResize = never;
    this.onLineFeed = never;
  }

  /** The addon reads the lines again next time. */
  outputChanged() {
    for (const forget of this._forget) forget();
  }

  /** Without a place yet: at the end of what is on the screen. */
  startOnScreen() {
    if (!this.getSelectionPosition()) this.select(this.cols, this.buffer.active.viewportY + this.rows - 1, 0);
  }

  // ---- what the addon calls, named as in xterm.js

  get buffer() {
    return this._term.buffer;
  }

  get cols() {
    return this._term.cols;
  }

  get rows() {
    return this._term.rows;
  }

  onCursorMove(listener) {
    this._forget.add(listener);
    return { dispose: () => this._forget.delete(listener) };
  }

  select(col, row, size) {
    this.clearSelection();
    const { baseY, cursorY } = this.buffer.active;
    this._place = { marker: this._term.registerMarker(row - baseY - cursorY), col, size };
  }

  clearSelection() {
    this._place?.marker.dispose();
    this._place = null;
  }

  getSelectionPosition() {
    if (!this._place || this._place.marker.isDisposed) return undefined;
    const { marker, col, size } = this._place;
    const end = col + size;
    const at = { x: col, y: marker.line };
    // It may go on in the next rows.
    return { start: at, end: size ? { x: end % this.cols, y: at.y + Math.floor(end / this.cols) } : at };
  }

  scrollLines(count) {
    if (!this.still) this._term.scrollLines(count);
  }

  registerMarker(offset) {
    return this._term.registerMarker(offset);
  }

  registerDecoration({ marker, x, width, backgroundColor }) {
    const standsOn = backgroundColor === STANDS_ON.background;
    const { text } = standsOn ? STANDS_ON : MARK;
    // On top: the match it stands on has a plain mark too.
    const layer = standsOn ? 'top' : 'bottom';
    const mark = this._term.registerDecoration({ marker, x, width, backgroundColor, foregroundColor: text, layer });
    if (standsOn) mark?.onRender(this._onStandsOn);
    return mark;
  }
}

function tool(name, className, title, onClick) {
  const node = button(`icon-button ${className}`.trim(), null, title, onClick);
  node.setAttribute('aria-label', title.replace(/\s*\(.*\)$/, ''));
  node.append(icon(name, 'button-svg'));
  return node;
}
