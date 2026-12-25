// The paths and web addresses in a terminal's output: underlined while Ctrl is held and the pointer is on one, and
// followed by Ctrl+click. Without Ctrl nothing is looked up, and a click is the terminal's or the program's.
//
// Hard rule (CLAUDE.md): nothing here writes to a session, and the press on a link isn't passed on to its program.
// The output is untrusted text: which parts of a line are links is decided in src/files/output.rs and src/web.rs.

const REST_MS = 60; // a line that changes sooner isn't looked up, so output that rushes by asks nothing
const MAX_ROWS = 50; // that one line wraps over

/** Whether a key or mouse event has Ctrl held down, and no other such key (AltGr is Ctrl+Alt). */
export const ctrlHeld = (event) => event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey;

/** A link provider for xterm.js, which draws the links and says when one is clicked. */
export class OutputLinks {
  /**
   * @param {object} options
   * @param {object} options.term   an xterm.js Terminal that is open
   * @param {(text: string) => Promise<{ start: number, end: number }[]>} options.find  the links in one line, by index
   * @param {(link: object, event: MouseEvent) => void} options.open  one of them got a Ctrl+click, or { address } of a
   *   link that the program made itself (OSC 8)
   */
  constructor({ term, find, open }) {
    this._term = term;
    this._find = find;
    this._open = open;
    this._held = false; // Ctrl is
    this._pointer = null; // the last mouse event in the terminal, while the pointer is there
    this._passing = false; // on its way over another row, see _askAgain
    this._over = false; // the pointer is on a link
    this._wanted = null; // the line the pointer is on
    this._known = null; // { text, links } of the line looked up last
    this._asking = false;
    this._timer = 0;

    this._listeners = new AbortController();
    const { signal } = this._listeners;
    const watch = (event) => this._hold(ctrlHeld(event));
    for (const type of ['keydown', 'keyup']) window.addEventListener(type, watch, { capture: true, signal });
    window.addEventListener('blur', () => this._hold(false), { signal });
    const screen = term.element.querySelector('.xterm-screen');
    this._screen = screen;
    screen.addEventListener('mousemove', (event) => {
      if (!event.isTrusted) return; // see _askAgain
      const isBack = !this._pointer;
      this._pointer = event;
      watch(event); // it may have gone down while another window had the keyboard
      if (isBack && this._held) this._askAgain(); // xterm.js doesn't look when it's back on the same character
    }, { signal });
    screen.addEventListener('mouseleave', () => (this._pointer = null), { signal });
    // xterm.js notes the press on this same element; its parent would select, or tell the program.
    screen.addEventListener('mousedown', (event) => {
      if (!this._over || event.button !== 0 || !ctrlHeld(event)) return;
      event.preventDefault();
      event.stopPropagation();
      term.focus();
    }, { signal });
    // Links that a program makes itself, with a text that can say anything. xterm.js finds them, and underlines them
    // without Ctrl too. It asks for none but http and https.
    term.options.linkHandler = {
      allowNonHttpProtocols: false,
      hover: () => (this._over = true),
      leave: () => (this._over = false),
      activate: (event, address) => this._follow({ address }, event),
    };
    this._disposables = [
      term.registerLinkProvider(this),
      term.onRender(() => this._held && this._askAgain()), // something else may be under the pointer now
    ];
  }

  dispose() {
    clearTimeout(this._timer);
    this._listeners.abort();
    for (const disposable of this._disposables) disposable.dispose();
  }

  /** For xterm.js: the links on row `y` of the buffer, from 1. */
  provideLinks(y, callback) {
    // None at all without Ctrl, or a double click would select the whole link and not a word.
    callback(this._held && !this._passing ? this._linksOn(y) : undefined);
  }

  _hold(held) {
    if (held === this._held) return;
    this._held = held;
    // Look again next time: a file may be there by then.
    this._wanted = null;
    this._known = null;
    clearTimeout(this._timer);
    this._askAgain();
  }

  /**
   * xterm.js asks for a row's links when the pointer comes to it from another one, and not when Ctrl goes down or an
   * answer arrives. So it hears that the pointer was on the next row for a moment. Only xterm.js's own links listen for
   * that: the event doesn't bubble, or a program that follows the mouse would be told as well.
   */
  _askAgain() {
    if (!this._pointer) return;
    const { clientX, clientY } = this._pointer;
    const { top, height } = this._screen.getBoundingClientRect();
    const row = height / this._term.rows;
    const next = clientY - row > top ? clientY - row : clientY + row;
    const move = (clientY) => this._screen.dispatchEvent(new MouseEvent('mousemove', { clientX, clientY }));
    this._passing = true;
    move(next);
    this._passing = false;
    move(clientY);
  }

  /** The links on row `y`, as far as they're known by now. */
  _linksOn(y) {
    const { text, cells } = lineAt(this._term, y);
    const known = this._known?.text === text;
    if (text !== this._wanted) {
      this._wanted = text;
      clearTimeout(this._timer);
      if (text && !known) this._timer = setTimeout(() => this._ask(), REST_MS);
    }
    if (!known) return [];
    return this._known.links.map((link) => ({
      range: { start: cells[link.start].start, end: cells[link.end - 1].end },
      text: text.slice(link.start, link.end),
      hover: () => (this._over = true),
      leave: () => (this._over = false),
      activate: (event) => this._follow(link, event),
    }));
  }

  _follow(link, event) {
    if (event.button === 0 && ctrlHeld(event)) this._open(link, event);
  }

  /** Look up the line the pointer is on. One at a time. */
  async _ask() {
    if (this._asking) {
      this._timer = setTimeout(() => this._ask(), REST_MS);
      return;
    }
    const text = this._wanted;
    this._asking = true;
    let links = [];
    try {
      links = await this._find(text);
    } catch (err) {
      console.warn('links in the output', err);
    }
    this._asking = false;
    if (text !== this._wanted) return; // the pointer or the output went on
    this._known = { text, links };
    this._askAgain();
  }
}

/**
 * The line that row `y` of the buffer (from 1) is part of, with all the rows it wraps over. `cells[i]`: where `text[i]`
 * is, as { start, end }. Empty when it's longer than anyone reads, or its start has gone from the buffer.
 */
function lineAt({ buffer: { active: buffer }, cols }, y) {
  let first = y - 1;
  while (first > 0 && buffer.getLine(first)?.isWrapped && y - first < MAX_ROWS) first--;
  const none = { text: '', cells: [] };
  if (buffer.getLine(first).isWrapped) return none;
  const cells = [];
  let text = '';
  let cell;
  for (let at = first, wraps = true; wraps; at++) {
    if (at - first === MAX_ROWS) return none;
    const row = buffer.getLine(at);
    wraps = Boolean(buffer.getLine(at + 1)?.isWrapped);
    for (let x = 0; x < Math.min(row.length, cols); x++) {
      cell = row.getCell(x, cell);
      const width = cell.getWidth();
      const chars = cell.getChars();
      if (!width) continue; // the second half of a wide character
      if (!chars && wraps && x === cols - 1) continue; // where one didn't fit anymore
      const where = { start: { x: x + 1, y: at + 1 }, end: { x: x + width, y: at + 1 } };
      text += chars || ' ';
      for (let i = 0; i < (chars.length || 1); i++) cells.push(where);
    }
  }
  return { text: text.trimEnd(), cells };
}
