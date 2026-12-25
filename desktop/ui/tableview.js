// A CSV or TSV file as a table (the viewer contract is in README.md, "The Files view").
//
// The backend reads and writes the file: `tableRead` gives rows, `tableEdit` changes one cell,
// row or column and leaves every other byte alone. An edit shows at once and is written behind
// it, one at a time, each against the stamp the last one left. When the file turns out to have
// changed, nothing is written and the table is read again.
//
// Only the cells in view are in the DOM. A small table is in memory as a whole (`data.all`),
// which sorting, filtering and editing need; of a big one, the pages in view are (`data.pages`).
// Two ways to count rows: the row in the file ("source", 0 is the first line) and the row on
// screen ("view", sorted and filtered, -1 is the header row). Edits always use the source row.
//
// Cells are untrusted text: textContent only, and an address in one is never opened.

import { showMenu } from './dialogs.js';
import { icon } from './icons.js';
import { button, el, plural } from './reviewparts.js';
import { setTip } from './tooltip.js';

const ROW = 25; // px, as in tableview.css
const HEAD = 29;
const PAGE = 5000; // rows in one answer, the most the backend gives
const EAGER = 20_000; // up to this many rows, a table that can't be edited is read as a whole too
const MAX_PAGES = 60; // of a big table, kept in memory
const MAX_HEIGHT = 30_000_000; // px; browsers stop at about 33 million
const EXTRA = 6; // rows drawn above and below what's in view

const MAX_PASTE = 1000; // cells at once
const MAX_COPY = 200_000;
const MAX_SHOWN = 300; // characters of a cell on screen
const MAX_TIP = 1000;
const MAX_REMEMBERED = 100; // files

const SAMPLE = 200; // rows the widths come from
const MIN_WIDTH = 48;
const MAX_WIDTH = 340;
const FONT = '12.5px "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif'; // as in tableview.css

const CHANGED = Symbol('the file changed on disk');
const LOST = 'This cell changed on disk while you were editing it. Enter saves your text, Esc drops it.';
const DELIMITERS = { ',': 'Comma', ';': 'Semicolon', '\t': 'Tab' };
const NUMBER = /^[+-]?(?:\d+|\d{1,3}(?:,\d{3})+)?(?:\.\d+)?(?:e[+-]?\d+)?\s?%?$/i;
const NUMBER_COMMA = /^[+-]?(?:\d+|\d{1,3}(?:\.\d{3})+)?(?:,\d+)?(?:e[+-]?\d+)?\s?%?$/i;

const reason = (err) => String(err?.message ?? err);
const clamp = (value, low, high) => Math.max(low, Math.min(high, value));
const count = (n) => n.toLocaleString('en-US');
const cells = (n) => `${count(n)} ${n === 1 ? 'cell' : 'cells'}`;
const oneKind = (text) => text.replace(/\r\n?/g, '\n');
const isAddress = (text) => /^https?:\/\/\S+$/i.test(text.trim());

/** A, B, ... Z, AA, ... */
export function columnName(column) {
  let name = '';
  for (let n = column + 1; n > 0; n = Math.floor((n - 1) / 26)) name = String.fromCharCode(65 + ((n - 1) % 26)) + name;
  return name;
}

/** The number a cell holds, or null. `comma`: written like 1.234,5, as in files separated by semicolons. */
export function toNumber(text, comma = false) {
  const value = text.trim();
  if (!/\d/.test(value) || !(comma ? NUMBER_COMMA : NUMBER).test(value)) return null;
  const plain = comma ? value.replaceAll('.', '').replace(',', '.') : value.replaceAll(',', '');
  return parseFloat(plain);
}

/** Rows as the text spreadsheets put on the clipboard. */
export function toTsv(rows) {
  if (rows.length === 1 && rows[0].length === 1) return rows[0][0];
  const quoted = (cell) => (/[\t\r\n]|^"/.test(cell) ? `"${cell.replaceAll('"', '""')}"` : cell);
  return rows.map((row) => row.map(quoted).join('\t')).join('\n');
}

/** What toTsv, Excel and Google Sheets write, as rows. */
export function fromTsv(text) {
  const rows = [];
  let row = [];
  let at = 0;
  const end = text.length;
  while (at <= end) {
    let cell = '';
    if (text[at] === '"') {
      const close = /^"((?:[^"]|"")*)"(?=[\t\r\n]|$)/.exec(text.slice(at));
      if (close) {
        cell = close[1].replaceAll('""', '"');
        at += close[0].length;
      }
    }
    const next = /[\t\r\n]/g;
    next.lastIndex = at;
    const stop = next.exec(text)?.index ?? end;
    cell += text.slice(at, stop);
    row.push(cell);
    at = stop;
    if (text[at] === '\t') {
      at++;
      continue;
    }
    rows.push(row);
    row = [];
    at += text.startsWith('\r\n', at) ? 2 : 1;
    if (at >= end) break; // a line break at the end doesn't start a row
  }
  return rows;
}

/** Without case and accents, so "da nang" finds "Đà Nẵng". */
function fold(text) {
  const lower = text.toLowerCase();
  // eslint-disable-next-line no-control-regex
  if (/^[\u0000-\u007f]*$/.test(lower)) return lower;
  return lower.normalize('NFD').replace(/\p{M}+/gu, '').replaceAll('đ', 'd');
}

const sameRow = (a, b) => Boolean(a && b) && a.length === b.length && a.every((cell, i) => cell === b[i]);

/** Where `row` is in `rows`, looking from `near` outwards, or -1. */
function findRow(rows, row, near) {
  for (let away = 0; near - away >= 0 || near + away < rows.length; away++) {
    if (sameRow(rows[near - away], row)) return near - away;
    if (sameRow(rows[near + away], row)) return near + away;
  }
  return -1;
}

let ruler = null;
function textWidth(text) {
  ruler ??= document.createElement('canvas').getContext('2d');
  ruler.font = FONT;
  // On screen all digits are as wide as a 0 (tabular-nums), which a canvas can't do.
  return ruler.measureText(text.replace(/\d/g, '0')).width;
}

/** A cell the way it's drawn: one line, not too long. */
function display(text) {
  const cut = text.length > MAX_SHOWN ? `${text.slice(0, MAX_SHOWN)}…` : text;
  return cut.replace(/\r\n?|\n/g, ' ↵ ');
}

export const createTable = (parts) => new TableView(parts);

class TableView {
  #doc;
  #api;
  #host;
  #gone = false;

  // { asked, delimiter, stamp, total, columns, readOnly, pages: Map(page -> rows), all: rows | null, done }
  #data = null;
  #delimiter = null; // what the user picked; null: recognize it
  #header = true;
  #generation = 0; // goes up when the rows were read anew, so row numbers from before don't count
  #queue = Promise.resolve(); // reading and writing the file, one at a time
  #writing = 0; // how many of those are edits
  #failures = 0; // edits that couldn't be written
  #reloading = false; // reading again is in the queue
  #force = false; // what's on screen isn't what's in the file
  #fetching = false;

  #order = null; // view row -> source row while sorted or filtered
  #sort = null; // { column, down }
  #filter = '';
  #cursor = { row: 0, column: 0 };
  #anchor = { row: 0, column: 0 }; // the other end of the selection
  // { row, column (source), original, before: its row, total, columns, view: only to read, lost, left }
  #editor = null;

  #auto = []; // widths that fit
  #widths = {}; // widths the user dragged, by column
  #numeric = [];
  #left = [0]; // where each column starts
  #numbers = 40; // width of the row numbers

  #version = 0; // goes up when what's drawn is out of date
  #drawn = ''; // what the rows in the DOM were drawn for
  #rows = new Map(); // view row -> { node, number, cells }
  #headCells = [];
  #firstColumn = 0;
  #frame = 0;
  #observer;
  #drag = null; // choosing cells: { area, x, y, moved, timer }; a width: { resize, column, x, width }
  #filterTimer = 0;

  constructor({ doc, api, host }) {
    this.#doc = doc;
    this.#api = api;
    this.#host = host;
    const saved = this.#recalled();
    this.#header = saved.header !== false;
    this.#delimiter = saved.delimiter in DELIMITERS ? saved.delimiter : null;
    this.#widths = { ...saved.widths };

    this.element = el('div', 'table-view');
    this.scroller = el('div', 'table-scroll');
    this.scroller.setAttribute('role', 'grid');
    this.scroller.setAttribute('aria-label', doc.name);
    this.canvas = el('div', 'table-canvas');
    this.head = el('div', 'table-head');
    this.head.setAttribute('role', 'row');
    // It has the keyboard focus all the time, see-through until there's something to edit. That
    // way typing, input methods and pasting reach a cell like any text field.
    this.area = el('textarea', 'table-editor');
    this.area.spellcheck = false;
    this.area.rows = 1;
    this.area.setAttribute('autocomplete', 'off');
    this.canvas.append(this.head, this.area);
    this.scroller.append(this.canvas);
    this.empty = el('p', 'table-empty');
    this.empty.hidden = true;
    this.note = el('p', 'table-note');
    this.note.hidden = true;
    this.element.append(this.scroller, this.empty, this.note);
    this.tools = this.#makeTools();

    this.#listen();
    this.#observer = new ResizeObserver(() => this.#draw());
    this.#observer.observe(this.scroller);
    this.#refreshTools();
    this.#reload();
  }

  // ---- the viewer contract

  update() {
    this.#refreshTools();
    // Our own edits change the stamp too: looked at again when the last one is written.
    if (this.#writing || this.#doc.stamp === this.#data?.stamp) return;
    this.#reload();
  }

  focus() {
    this.area.focus({ preventScroll: true });
  }

  /** Whether edits are being written just now, one after the other. */
  get writing() {
    return this.#writing > 0;
  }

  /** Whether something typed isn't in the file yet. */
  get editing() {
    return this.#writing > 0 || this.#unsaved;
  }

  /**
   * Saves the cell being edited and waits until everything is written. False when something
   * couldn't be: the text is then in its cell's editor again.
   */
  async commit() {
    if (this.#editor?.lost && this.#unsaved) {
      this.#host.message(LOST, 'warn');
      this.focus();
      return false;
    }
    const failures = this.#failures;
    if (this.#editor) await this.#saveEditor();
    await this.#queue;
    return failures === this.#failures;
  }

  destroy() {
    if (this.#editor?.lost && this.#unsaved) this.#host.copy(this.area.value, "the text that couldn't be saved");
    else if (this.#editor) this.#saveEditor();
    this.#gone = true;
    this.#observer.disconnect();
    cancelAnimationFrame(this.#frame);
    clearTimeout(this.#filterTimer);
    clearInterval(this.#drag?.timer);
    this.element.replaceChildren();
  }

  // ---- what's remembered per file

  get #key() {
    return this.#doc.file || `${this.#doc.dir}/${this.#doc.path}`;
  }

  #recalled() {
    return this.#host.recall('tables', {})?.[this.#key] ?? {};
  }

  #remember(change) {
    const { [this.#key]: mine, ...others } = this.#host.recall('tables', {}) ?? {};
    // The newest last, so that the oldest ones go.
    const recent = Object.entries(others).slice(1 - MAX_REMEMBERED);
    this.#host.remember('tables', { ...Object.fromEntries(recent), [this.#key]: { ...mine, ...change } });
  }

  // ---- rows, in the file and on screen

  /** The source row of the first one under the header. */
  get #first() {
    return this.#header ? 1 : 0;
  }

  /** How many rows are under the header. */
  get #count() {
    if (!this.#data) return 0;
    return this.#order ? this.#order.length : Math.max(0, this.#data.total - this.#first);
  }

  get #columns() {
    return this.#data?.columns ?? 0;
  }

  #sourceOf(view) {
    if (view < 0) return 0;
    return this.#order ? (this.#order[view] ?? 0) : view + this.#first;
  }

  /** -1 for the header row; null when it's filtered out. */
  #viewOf(source) {
    if (source < this.#first) return -1;
    if (!this.#order) return source - this.#first;
    const view = this.#order.indexOf(source);
    return view < 0 ? null : view;
  }

  /** The cells of a source row, or undefined while they aren't loaded. */
  #row(source) {
    const { all, pages } = this.#data;
    return all ? all[source] : pages.get(Math.floor(source / PAGE))?.[source % PAGE];
  }

  #text(view, column) {
    return this.#row(this.#sourceOf(view))?.[column] ?? '';
  }

  #clampRow(view) {
    const top = this.#header && this.#data?.total ? -1 : 0;
    return clamp(view, top, Math.max(top, this.#count - 1));
  }

  get #range() {
    const [a, b] = [this.#cursor, this.#anchor];
    return {
      top: Math.min(a.row, b.row),
      bottom: Math.max(a.row, b.row),
      left: Math.min(a.column, b.column),
      right: Math.max(a.column, b.column),
    };
  }

  /** Why nothing can be changed, or ''. */
  get #locked() {
    const why = this.#doc.readOnly || this.#data?.readOnly;
    if (why) return `Read-only: ${why}.`;
    return this.#data?.all ? '' : 'The table is still loading.';
  }

  // ---- reading

  #enqueue(task) {
    const result = this.#queue.then(task);
    this.#queue = result.catch((err) => console.error('table', err));
    return result;
  }

  #reload() {
    if (this.#reloading) return;
    this.#reloading = true;
    this.#enqueue(() => {
      this.#reloading = false;
      return this.#read();
    });
  }

  #ask(page) {
    return this.#api.tableRead(this.#doc.dir, this.#doc.path, {
      delimiter: this.#delimiter,
      from: page * PAGE,
      count: PAGE,
    });
  }

  /** Read the file again. What's on screen stays until the new rows are there. */
  async #read() {
    const fresh = !this.#data;
    const asked = this.#delimiter;
    let first = this.#data?.all === null ? this.#pagesInView() : [0];
    let data = null;
    let changes = 0;
    for (let page = first[0]; page >= 0; ) {
      let answer;
      try {
        answer = await this.#ask(page);
      } catch (err) {
        if (!this.#gone) this.#fail(reason(err));
        return;
      }
      // Nobody waits for this one anymore.
      if (this.#gone || this.#reloading) return;
      if (page > 0 && answer.from >= answer.total) {
        page = Math.max(0, Math.ceil(answer.total / PAGE) - 1); // it got shorter
        first = [page];
        continue;
      }
      if (data && answer.stamp !== data.stamp) {
        // It changed between two pages: from the top.
        data = null;
        changes++;
        page = first[0];
        continue;
      }
      if (!data) {
        const known = this.#data;
        if (known?.done && known.stamp === answer.stamp && known.asked === asked && !this.#force) return;
        const { delimiter, stamp, total, columns, readOnly } = answer;
        data = { asked, delimiter, stamp, total, columns, readOnly, pages: new Map(), all: null, done: false };
      }
      data.pages.set(page, answer.rows);
      this.#join(data);
      if (fresh && data.pages.size === 1) this.#show(data);
      page = -1;
      if (data.all) break;
      page = first.find((at) => !data.pages.has(at) && at * PAGE < data.total) ?? -1;
      const whole = (!data.readOnly || data.total <= EAGER) && changes < 5;
      if (page < 0 && whole) for (page = 0; data.pages.has(page); ) page++;
    }
    data.done = true;
    this.#show(data);
  }

  /** Once every page is there, the table is one list. */
  #join(data) {
    if (data.pages.size < Math.ceil(data.total / PAGE)) return;
    data.all = [];
    for (let page = 0; data.pages.has(page); page++) for (const row of data.pages.get(page)) data.all.push(row);
    data.pages.clear();
  }

  /** The pages with the rows on screen. */
  #pagesInView() {
    const { from, to } = this.#rowsInView();
    const [low, high] = [from, Math.max(from, to - 1)].map((view) => Math.floor(this.#sourceOf(view) / PAGE));
    return Array.from({ length: high - low + 1 }, (_, i) => low + i);
  }

  /** Read what's in view of a table that's too big to load as a whole. */
  #fetch() {
    const data = this.#data;
    if (data.all || this.#fetching || data.failed) return;
    const page = this.#pagesInView().find((at) => !data.pages.has(at) && at * PAGE < data.total);
    if (page === undefined) return;
    this.#fetching = true;
    this.#ask(page)
      .then(
        (answer) => {
          if (data !== this.#data || this.#gone) return;
          if (answer.stamp !== data.stamp) {
            // Another file by now. Usually update() comes first; one that's still being written can wait a bit.
            data.failed = true;
            setTimeout(() => data === this.#data && !this.#gone && this.#reload(), 1000);
            return;
          }
          data.pages.set(page, answer.rows);
          if (data.pages.size > MAX_PAGES) {
            const far = [...data.pages.keys()].reduce((a, b) => (Math.abs(b - page) > Math.abs(a - page) ? b : a));
            data.pages.delete(far);
          }
          // Further down, numbers get longer. Only wider, so that nothing jumps back.
          for (const row of answer.rows.slice(-20)) {
            row.forEach((text, column) => {
              if (text) this.#auto[column] = Math.max(this.#auto[column] ?? 0, this.#fit(text));
            });
          }
          this.#join(data);
          this.#changed();
        },
        (err) => {
          data.failed = true;
          if (data === this.#data && !this.#gone) this.#host.message(reason(err), 'bad');
        },
      )
      .finally(() => {
        this.#fetching = false;
        this.#draw(); // the view may be somewhere else by now
      });
  }

  #fail(text) {
    if (this.#data) {
      this.#host.message(text, 'bad');
      return;
    }
    this.empty.textContent = text;
    this.empty.hidden = false;
  }

  #show(data) {
    const old = this.#data;
    const place = old && [this.#cursor, this.#anchor].map(({ row }) => (row < 0 ? -1 : this.#sourceOf(row)));
    this.#data = data;
    this.#force = false;
    if (old !== data) this.#generation++;
    if (!old || old.delimiter !== data.delimiter || this.#auto.length !== data.columns) this.#fitColumns();
    if (!data.all) {
      this.#sort = null;
      this.#filter = this.filter.value = '';
    } else if (this.#sort && this.#sort.column >= data.columns) {
      this.#sort = null;
    }
    this.#arrange();
    if (this.#editor && old && old !== data) this.#moveEditor();
    if (place) {
      [this.#cursor, this.#anchor].forEach((end, i) => {
        end.row = place[i] < 0 ? -1 : (this.#viewOf(place[i]) ?? 0);
      });
      if (this.#editor) this.#cursor.row = this.#anchor.row = this.#viewOf(this.#editor.row) ?? 0;
    }
    this.#changed();
  }

  // ---- sorting and filtering: only the order on screen

  #arrange() {
    const all = this.#data?.all;
    const words = fold(this.#filter).split(/\s+/).filter(Boolean);
    if (!all || (!this.#sort && !words.length)) {
      this.#order = null;
      return;
    }
    const order = [];
    for (let row = this.#first; row < all.length; row++) {
      const text = words.length ? fold(all[row].join('\n')) : '';
      // The row being edited stays, whatever happens around it.
      if (words.every((word) => text.includes(word)) || row === this.#editor?.row) order.push(row);
    }
    if (this.#sort) {
      const { column, down } = this.#sort;
      const comma = this.#data.delimiter === ';';
      const values = new Map(order.map((row) => [row, (all[row][column] ?? '').trim()]));
      const filled = [...values.values()].filter(Boolean);
      const numbers = filled.length > 0 && filled.every((value) => toNumber(value, comma) !== null);
      const text = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
      const compare = numbers ? (a, b) => a - b : text.compare;
      const keys = new Map([...values].map(([row, value]) => [row, numbers && value ? toNumber(value, comma) : value]));
      order.sort((a, b) => {
        // Empty cells come last, in both directions.
        const empty = (values.get(a) === '') - (values.get(b) === '');
        if (empty) return empty;
        return (down ? -1 : 1) * compare(keys.get(a), keys.get(b)) || a - b;
      });
    }
    this.#order = order;
  }

  /** Arrange the rows anew after `change`, with the selection on the same row if it's still there. */
  #rearrange(change) {
    this.#leaveEditor();
    const { row, column } = this.#cursor;
    const source = row < 0 ? -1 : this.#sourceOf(row);
    change();
    this.#arrange();
    this.#cursor = { row: this.#clampRow(source < 0 ? -1 : (this.#viewOf(source) ?? 0)), column };
    this.#anchor = { ...this.#cursor };
    this.#changed();
    this.#reveal();
  }

  #sortBy(column, down) {
    if (!this.#data?.all) return;
    this.#rearrange(() => {
      this.#sort = column === null ? null : { column, down };
    });
    // Sorting is for what comes first.
    this.#select(0, this.#cursor.column);
  }

  // ---- writing

  /**
   * Write `edits`, all together. If that isn't possible, the table shows what's in the file again.
   * Resolves to null, CHANGED, or why not.
   */
  #save(edits) {
    const { dir, path } = this.#doc;
    const generation = this.#generation;
    this.#writing++;
    this.#host.typing(); // before anyone can close the window
    return this.#enqueue(async () => {
      const { delimiter, stamp: before } = this.#data;
      let problem = generation === this.#generation ? null : CHANGED;
      if (problem === null) {
        try {
          const { saved, stamp } = await this.#api.tableEdit(dir, path, { delimiter, stamp: before, edits });
          if (saved) {
            this.#data.stamp = stamp;
            await this.#host.saved(this.#doc, before, stamp);
          } else {
            problem = CHANGED;
          }
        } catch (err) {
          problem = reason(err);
        }
      }
      if (problem !== null) this.#failures++;
      if (problem !== null && generation === this.#generation) {
        this.#force = true;
        await this.#read();
      }
      this.#writing--;
      this.#host.typing();
      if (!this.#writing && this.#doc.stamp !== this.#data.stamp) this.#reload();
      return problem;
    });
  }

  /** `changes`: [{ row, column, value }], source rows. */
  #put(changes) {
    const { all } = this.#data;
    for (const { row, column, value } of changes) {
      while (all[row].length <= column) all[row].push('');
      all[row][column] = value;
      const head = row < this.#first;
      if (value && !head && toNumber(value, this.#data.delimiter === ';') === null) this.#numeric[column] = false;
      this.#auto[column] = Math.max(this.#auto[column], this.#fit(value, head));
    }
    this.#changed();
    return this.#save(changes.map((change) => ({ kind: 'cell', ...change })));
  }

  /** Many cells at once: [{ row, column, value }]. `said`: what to say when it worked. */
  async #putAll(changes, said) {
    const news = changes.filter(({ row, column, value }) => (this.#row(row)?.[column] ?? '') !== value);
    const problem = news.length ? await this.#put(news) : null;
    if (problem === null) this.#host.message(said, 'good');
    else this.#host.message(problem === CHANGED ? 'The file changed on disk, so nothing was changed. Here it is now; try again.' : problem, 'warn');
  }

  /** Add or remove rows or columns. `apply` does the same to what's in memory. */
  async #restructure(edits, apply) {
    this.#leaveEditor();
    const data = this.#data;
    apply(data);
    data.total = data.all.length;
    data.columns = data.all.reduce((most, row) => Math.max(most, row.length), 0);
    if (this.#auto.length !== data.columns) this.#fitColumns();
    for (const end of [this.#cursor, this.#anchor]) end.row = this.#clampRow(end.row);
    this.#changed();
    this.#reveal();
    const problem = await this.#save(edits);
    if (problem === CHANGED) {
      this.#host.message('The file changed on disk, so nothing was changed. Here it is now; try again.', 'warn');
    } else if (problem !== null) {
      this.#host.message(problem, 'bad');
    }
  }

  /** `row`: the source row it becomes. `view`: its place on screen. */
  #insertRow(row, view) {
    this.#restructure([{ kind: 'insertRow', row }], (data) => {
      data.all.splice(row, 0, Array(Math.max(1, data.columns)).fill(''));
      if (this.#order) {
        this.#order = this.#order.map((source) => (source >= row ? source + 1 : source));
        this.#order.splice(view, 0, row);
      }
      this.#cursor = { row: this.#order ? view : row - this.#first, column: this.#cursor.column };
      this.#anchor = { ...this.#cursor };
    });
  }

  #deleteRows(sources) {
    // From the bottom, so the numbers of the others still hold.
    const rows = [...sources].sort((a, b) => b - a);
    this.#restructure(
      rows.map((row) => ({ kind: 'deleteRow', row })),
      (data) => {
        const away = new Set(rows);
        const left = [];
        const moved = new Map();
        data.all.forEach((row, source) => {
          if (away.has(source)) return;
          moved.set(source, left.length);
          left.push(row);
        });
        data.all = left;
        if (this.#order) this.#order = this.#order.filter((row) => !away.has(row)).map((row) => moved.get(row));
        this.#cursor.row = Math.min(this.#cursor.row, this.#anchor.row);
        this.#anchor = { ...this.#cursor };
      },
    );
  }

  #insertColumn(column) {
    this.#restructure([{ kind: 'insertColumn', column }], (data) => {
      for (const row of data.all) if (row.length >= column) row.splice(column, 0, '');
      this.#auto.splice(column, 0, 90);
      this.#numeric.splice(column, 0, false);
      this.#shiftColumns(column, 1);
      this.#cursor.column = this.#anchor.column = column;
    });
  }

  #deleteColumns(from, to) {
    const columns = [];
    for (let column = to; column >= from; column--) columns.push(column);
    this.#restructure(
      columns.map((column) => ({ kind: 'deleteColumn', column })),
      (data) => {
        for (const column of columns) {
          for (const row of data.all) {
            if (row.length > column) row.splice(column, 1);
            if (!row.length) row.push(''); // a line without cells is one empty cell
          }
          this.#auto.splice(column, 1);
          this.#numeric.splice(column, 1);
          this.#shiftColumns(column, -1);
        }
        this.#cursor.column = this.#anchor.column = Math.max(0, from - (from >= this.#auto.length ? 1 : 0));
      },
    );
  }

  /** What belongs to a column moves along when one is added or removed before it. */
  #shiftColumns(column, by) {
    const widths = {};
    for (const [key, width] of Object.entries(this.#widths)) {
      const at = Number(key);
      if (by < 0 && at === column) continue;
      widths[at >= column ? at + by : at] = width;
    }
    this.#widths = widths;
    if (Object.keys(widths).length || this.#recalled().widths) this.#remember({ widths });
    if (!this.#sort || this.#sort.column < column) return;
    if (by < 0 && this.#sort.column === column) this.#sort = null;
    else this.#sort.column += by;
  }

  // ---- editing a cell

  /** `value`: what's in the editor at first; the cell's text when left out. */
  #edit({ value = null, typed = false } = {}) {
    if (!this.#data || !this.#columns || !this.#data.total) return;
    const { row: view, column } = this.#cursor;
    const row = this.#sourceOf(view);
    const now = this.#row(row);
    if (!now) return;
    const original = now[column] ?? '';
    const locked = this.#locked;
    if (locked && value !== null) return;
    this.#anchor = { ...this.#cursor };
    this.#editor = {
      row,
      column,
      original,
      before: [...now],
      total: this.#data.total,
      columns: this.#data.columns,
      view: Boolean(locked), // to read a long cell, and copy from it
      lost: false,
      left: null,
    };
    this.area.readOnly = Boolean(locked);
    this.area.classList.add('editing');
    this.area.classList.toggle('locked', Boolean(locked));
    if (!typed) {
      this.area.value = value ?? original;
      this.area.setSelectionRange(this.area.value.length, this.area.value.length);
    }
    this.#reveal();
    this.#paint();
    this.#sizeEditor();
  }

  /** Big enough for its text, as long as there's room. */
  #sizeEditor() {
    const editor = this.#editor;
    if (!editor) return;
    const { clientWidth, scrollLeft } = this.scroller;
    const cell = this.#width(editor.column);
    const room = Math.max(cell, Math.min(460, clientWidth - this.#numbers - 12));
    const longest = this.area.value.split('\n').reduce((most, line) => Math.max(most, textWidth(line.slice(0, 200))), 0);
    const width = clamp(Math.ceil(longest) + 28, cell + 1, room);
    const start = this.#numbers + this.#left[editor.column];
    editor.left = Math.max(this.#numbers + scrollLeft, Math.min(start, scrollLeft + clientWidth - width - 2));
    editor.width = width;
    this.area.style.width = `${width}px`;
    this.area.style.height = '0';
    this.area.style.height = `${clamp(this.area.scrollHeight + 2, ROW + 1, 220)}px`;
    this.#placeEditor();
  }

  /** Back to being see-through over the selected cell. */
  #restEditor() {
    this.#editor = null;
    this.area.classList.remove('editing', 'locked', 'lost');
    this.area.readOnly = Boolean(this.#locked);
    this.area.value = '';
    this.area.style.height = '';
    this.#paint();
    this.#placeEditor();
  }

  /** The editor holds another text than its cell. */
  get #unsaved() {
    const editor = this.#editor;
    return Boolean(editor) && !editor.view && this.area.value !== oneKind(editor.original);
  }

  /** The focus goes elsewhere: that saves, unless it isn't clear where to. */
  #leaveEditor() {
    if (!this.#editor) return;
    if (this.#editor.lost) {
      if (this.#unsaved) this.#sayLost(this.area.value);
      this.#restEditor();
    } else {
      this.#saveEditor();
    }
  }

  async #saveEditor() {
    const editor = this.#editor;
    let value = this.area.value;
    this.#restEditor();
    if (editor.view || value === oneKind(editor.original)) return;
    // A text field knows only one kind of line break.
    if (editor.original.includes('\r\n')) value = value.replaceAll('\n', '\r\n');
    const { row, column } = editor;
    const problem = await this.#put([{ row, column, value }]);
    if (problem !== null) this.#retry(editor, value, problem);
  }

  #sayLost(value) {
    const text = display(value);
    this.#host.message(
      `${this.#doc.name} changed on disk. “${text.length > 60 ? `${text.slice(0, 60)}…` : text}” wasn't saved.`,
      'warn',
    );
  }

  /** What was typed couldn't be written: open the cell again with it. */
  #retry(editor, value, problem) {
    if (this.#gone || this.#editor || this.#locked || !this.#data.total) {
      this.#sayLost(value);
      return;
    }
    const { row, sure } = this.#locate(editor);
    const view = this.#viewOf(row);
    if (view === null) {
      this.#sayLost(value);
      return;
    }
    this.#cursor = { row: view, column: Math.min(editor.column, this.#columns - 1) };
    this.#edit({ value: oneKind(value) });
    if (this.#editor && !sure) this.#markLost();
    this.#host.message(
      problem === CHANGED ? "The file changed on disk, so your text isn't saved yet. Enter saves it, Esc drops it." : problem,
      problem === CHANGED ? 'warn' : 'bad',
    );
  }

  /** The cell an editor was opened on, in the rows there are now: { row, sure }. */
  #locate({ row, column, original, before, total, columns }) {
    const { all, columns: now } = this.#data;
    if (now === columns) {
      const found = findRow(all, before, row);
      if (found >= 0) return { row: found, sure: true };
      // Another cell of the row changed.
      if (all.length === total && (all[row]?.[column] ?? '') === original) return { row, sure: true };
    }
    return { row: Math.min(row, all.length - 1), sure: false };
  }

  /** The file changed while a cell is open: stay on the same row, wherever it is now. */
  #moveEditor() {
    const editor = this.#editor;
    const typed = this.#unsaved;
    if (editor.view || !this.#data.all || !this.#data.total) {
      if (typed) this.#sayLost(this.area.value);
      this.#restEditor();
      return;
    }
    const { row, sure } = this.#locate(editor);
    editor.row = row;
    editor.column = Math.min(editor.column, this.#columns - 1);
    this.#cursor.column = this.#anchor.column = editor.column;
    editor.total = this.#data.total;
    editor.columns = this.#columns;
    editor.before = [...this.#row(row)];
    editor.original = editor.before[editor.column] ?? '';
    if (this.#order && !this.#order.includes(row) && row >= this.#first) this.#order.push(row);
    if (!typed) this.area.value = editor.original;
    if (!typed || sure || editor.lost) return;
    this.#markLost();
    this.#host.message(LOST, 'warn');
  }

  /** It isn't certain that this is still the right cell, so only Enter saves. */
  #markLost() {
    this.#editor.lost = true;
    this.area.classList.add('lost');
  }

  // ---- selection

  #select(row, column, extend = false) {
    if (!this.#data) return;
    this.#cursor = { row: this.#clampRow(row), column: clamp(column, 0, Math.max(0, this.#columns - 1)) };
    if (!extend) this.#anchor = { ...this.#cursor };
    this.#reveal();
    this.#paint();
    this.#placeEditor();
  }

  #selectRange(top, left, bottom, right) {
    // The cursor is where the range starts, so typing goes there.
    this.#cursor = { row: this.#clampRow(top), column: left };
    this.#anchor = { row: this.#clampRow(bottom), column: right };
    this.#paint();
    this.#placeEditor();
  }

  #selectAll() {
    this.#selectRange(this.#header ? -1 : 0, 0, this.#count - 1, Math.max(0, this.#columns - 1));
  }

  /** Scroll just enough to see the cursor. */
  #reveal() {
    const { scroller } = this;
    const { row, column } = this.#cursor;
    const view = scroller.clientHeight - HEAD;
    if (row >= 0 && view > 0) {
      const offset = this.#offset();
      const top = row * ROW;
      if (top < offset) this.#scrollTo(top);
      else if (top + ROW > offset + view) this.#scrollTo(top + ROW - view);
    }
    const width = scroller.clientWidth - this.#numbers;
    const [left, right] = [this.#left[column] ?? 0, this.#left[column + 1] ?? 0];
    if (left < scroller.scrollLeft || right - left > width) scroller.scrollLeft = left;
    else if (right > scroller.scrollLeft + width) scroller.scrollLeft = right - width + 1;
    this.#draw();
  }

  async #copy() {
    const { top, bottom, left, right } = this.#range;
    const total = (bottom - top + 1) * (right - left + 1);
    if (!this.#data?.total || !this.#columns) return;
    if (total > MAX_COPY) {
      this.#host.message(`That's ${cells(total)}; at most ${count(MAX_COPY)} can be copied at once.`, 'warn');
      return;
    }
    const data = this.#data;
    const extra = new Map(); // pages of a big table that aren't in memory
    const rows = [];
    try {
      for (let view = top; view <= bottom; view++) {
        const source = this.#sourceOf(view);
        let row = this.#row(source);
        if (!row) {
          const page = Math.floor(source / PAGE);
          if (!extra.has(page)) extra.set(page, (await this.#ask(page)).rows);
          if (data !== this.#data) return;
          row = extra.get(page)[source % PAGE] ?? [];
        }
        rows.push(Array.from({ length: right - left + 1 }, (_, i) => row[left + i] ?? ''));
      }
    } catch (err) {
      this.#host.message(reason(err), 'bad');
      return;
    }
    this.#host.copy(toTsv(rows), cells(total));
  }

  #paste(text) {
    if (!text || !this.#data?.total) return;
    if (this.#locked) {
      this.#host.message(this.#locked, 'info');
      return;
    }
    const { top, bottom, left, right } = this.#range;
    let grid = fromTsv(text);
    // One value for all selected cells.
    if (grid.length === 1 && grid[0].length === 1 && (bottom > top || right > left)) {
      const row = Array(right - left + 1).fill(grid[0][0]);
      grid = Array.from({ length: bottom - top + 1 }, () => row);
    }
    const changes = [];
    let all = 0;
    let outside = 0;
    grid.forEach((row, y) =>
      row.forEach((value, x) => {
        all++;
        if (top + y >= this.#count || left + x >= this.#columns) outside++;
        else if (changes.length < MAX_PASTE) changes.push({ row: this.#sourceOf(top + y), column: left + x, value });
      }),
    );
    const fits = all - outside;
    const notes = [`Pasted ${fits > MAX_PASTE ? `the first ${count(MAX_PASTE)} of ${cells(fits)}` : cells(fits)}.`];
    if (fits > MAX_PASTE) notes.push("More at once isn't possible.");
    if (outside) notes.push(`${cells(outside)} didn't fit: add rows or columns first.`);
    if (grid.length > 1 || grid[0].length > 1) {
      const width = Math.max(...grid.map((row) => row.length));
      this.#selectRange(top, left, Math.min(top + grid.length, this.#count) - 1, Math.min(left + width, this.#columns) - 1);
    }
    this.#putAll(changes, notes.join(' '));
  }

  /** Empties the selected cells. */
  #clear() {
    if (this.#locked) {
      this.#host.message(this.#locked, 'info');
      return;
    }
    const { top, bottom, left, right } = this.#range;
    const changes = [];
    for (let view = top; view <= bottom; view++) {
      for (let column = left; column <= right; column++) {
        if (this.#text(view, column)) changes.push({ row: this.#sourceOf(view), column, value: '' });
      }
      if (changes.length > MAX_PASTE) {
        this.#host.message(`At most ${cells(MAX_PASTE)} can be emptied at once. Delete rows or columns with a right-click.`, 'warn');
        return;
      }
    }
    if (changes.length) this.#putAll(changes, `Emptied ${cells(changes.length)}.`);
  }

  // ---- keyboard

  #onKeyDown(event) {
    if (event.isComposing) return;
    if (this.#editor) this.#onEditorKey(event);
    else this.#onTableKey(event);
  }

  #onEditorKey(event) {
    const { key, altKey, shiftKey, ctrlKey } = event;
    if (key === 'Enter' && altKey) {
      if (!this.area.readOnly) this.area.setRangeText('\n', this.area.selectionStart, this.area.selectionEnd, 'end');
      this.#sizeEditor();
    } else if (key === 'Enter' && !shiftKey) {
      this.#saveEditor();
      this.#select(this.#cursor.row + 1, this.#cursor.column);
    } else if (key === 'Tab' && !ctrlKey) {
      this.#saveEditor();
      this.#step(shiftKey ? -1 : 1);
    } else if (key === 'Escape') {
      this.#restEditor();
    } else if (ctrlKey && !altKey && key.toLowerCase() === 's') {
      this.#saveEditor();
      return; // and whatever else Ctrl+S does
    } else {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  }

  #onTableKey(event) {
    const { key, shiftKey: shift, ctrlKey: ctrl } = event;
    // Ctrl+Alt is AltGr: a character.
    if (event.altKey || event.metaKey) return;
    const { row, column } = this.#cursor;
    const page = Math.max(1, Math.floor((this.scroller.clientHeight - HEAD) / ROW) - 1);
    const letter = ctrl ? (/^[a-z]$/i.test(key) ? key.toLowerCase() : /^Key([A-Z])$/.exec(event.code)?.[1].toLowerCase()) : '';
    const top = this.#header ? -1 : 0;
    const act = ctrl
      ? {
          ArrowUp: () => this.#select(0, column, shift),
          ArrowDown: () => this.#select(this.#count - 1, column, shift),
          ArrowLeft: () => this.#select(row, 0, shift),
          ArrowRight: () => this.#select(row, this.#columns - 1, shift),
          Home: () => this.#select(top, 0, shift),
          End: () => this.#select(this.#count - 1, this.#columns - 1, shift),
        }[key] ??
        (shift
          ? null
          : { c: () => this.#copy(), a: () => this.#selectAll(), f: () => this.#findRows(), z: () => {} }[letter])
      : {
          ArrowUp: () => this.#select(row - 1, column, shift),
          ArrowDown: () => this.#select(row + 1, column, shift),
          ArrowLeft: () => this.#select(row, column - 1, shift),
          ArrowRight: () => this.#select(row, column + 1, shift),
          Home: () => this.#select(row, 0, shift),
          End: () => this.#select(row, this.#columns - 1, shift),
          PageUp: () => this.#select(row - page, column, shift),
          PageDown: () => this.#select(row + page, column, shift),
          Enter: () => (shift ? this.#select(row - 1, column) : this.#edit()),
          F2: () => this.#edit(),
          Delete: () => this.#clear(),
          Backspace: () => this.#edit({ value: '' }),
        }[key];
    if (act) {
      act();
    } else if (key === 'Tab' && !ctrl) {
      if (!this.#step(shift ? -1 : 1)) return; // out of the table
    } else if (key === 'Escape' && (row !== this.#anchor.row || column !== this.#anchor.column)) {
      this.#select(row, column);
    } else {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  }

  /** To the next cell, or the previous one, across rows. False at the end of the table. */
  #step(by) {
    let { row, column } = this.#cursor;
    column += by;
    if (column < 0 || column >= this.#columns) {
      row += by;
      column = by > 0 ? 0 : this.#columns - 1;
    }
    if (this.#clampRow(row) !== row) return false;
    this.#select(row, column);
    return true;
  }

  #findRows() {
    if (this.filter.disabled) return;
    this.filter.focus();
    this.filter.select();
  }

  // ---- mouse

  /** What's at a point of the window, as { area: 'corner' | 'head' | 'number' | 'cell', row, column, beyond }. */
  #at({ clientX, clientY }) {
    const box = this.scroller.getBoundingClientRect();
    const [x, y] = [clientX - box.left, clientY - box.top];
    const across = x - this.#numbers + this.scroller.scrollLeft;
    const row = Math.floor((y - HEAD + this.#offset()) / ROW);
    const area = y < HEAD ? (x < this.#numbers ? 'corner' : 'head') : x < this.#numbers ? 'number' : 'cell';
    return {
      area,
      row,
      column: this.#columnAt(across),
      beyond: across >= this.#left[this.#columns] || (area !== 'head' && row >= this.#count),
      scrollbar: x >= this.scroller.clientWidth || y >= this.scroller.clientHeight,
    };
  }

  #onPointerDown(event) {
    if (event.target === this.area || !this.#data) return;
    const at = this.#at(event);
    if (at.scrollbar) return;
    this.#leaveEditor();
    this.focus();
    if (event.button !== 0) return; // a right click selects when its menu opens
    const handle = event.target.closest('.table-resize');
    if (handle) {
      this.#startResize(event, Number(handle.dataset.column));
      return;
    }
    if (event.target.closest('.table-sort')) return;
    if (at.area === 'corner') {
      this.#selectAll();
      return;
    }
    if (at.beyond) return;
    if (event.ctrlKey && at.area === 'cell') {
      const text = this.#text(at.row, at.column);
      if (isAddress(text)) this.#host.copy(text.trim(), 'the address');
    }
    this.#extendTo(at, event.shiftKey);
    this.#drag = { area: at.area, x: event.clientX, y: event.clientY, timer: 0 };
    this.#drag.timer = setInterval(() => this.#dragOn(true), 60);
    this.scroller.setPointerCapture(event.pointerId);
  }

  #extendTo({ area, row, column }, extend) {
    if (area === 'number') {
      const from = extend ? this.#anchor.row : row;
      this.#cursor = { row: this.#clampRow(row), column: Math.max(0, this.#columns - 1) };
      this.#anchor = { row: this.#clampRow(from), column: 0 };
      if (!extend) [this.#cursor.column, this.#anchor.column] = [0, Math.max(0, this.#columns - 1)];
      this.#paint();
      this.#placeEditor();
    } else if (area === 'head' && !this.#header) {
      if (extend) this.#cursor = { row: 0, column };
      else this.#selectRange(0, column, this.#count - 1, column);
      this.#paint();
    } else {
      this.#select(area === 'head' ? -1 : row, column, extend);
    }
  }

  #dragOn(repeat) {
    const drag = this.#drag;
    if (!drag || drag.resize) return;
    const box = this.scroller.getBoundingClientRect();
    const outside = drag.x < box.left + this.#numbers || drag.x > box.right || drag.y < box.top + HEAD || drag.y > box.bottom;
    // The timer is for scrolling on while the pointer rests outside.
    if (repeat && (!outside || !drag.moved)) return;
    const at = this.#at({ clientX: clamp(drag.x, box.left, box.right), clientY: clamp(drag.y, box.top, box.bottom + ROW) });
    this.#extendTo({ area: drag.area, row: drag.area === 'head' ? -1 : Math.max(0, at.row), column: at.column }, true);
    if (drag.area === 'number') this.#reveal();
  }

  #onPointerMove(event) {
    const drag = this.#drag;
    if (!drag) return;
    if (drag.resize) {
      this.#widths[drag.column] = Math.round(clamp(drag.width + event.clientX - drag.x, 32, 1200));
      this.#changed();
      return;
    }
    if (!drag.moved && Math.abs(event.clientX - drag.x) + Math.abs(event.clientY - drag.y) < 4) return;
    Object.assign(drag, { x: event.clientX, y: event.clientY, moved: true });
    this.#dragOn(false);
  }

  #onPointerUp() {
    if (!this.#drag) return;
    clearInterval(this.#drag.timer);
    if (this.#drag.resize) this.#remember({ widths: this.#widths });
    this.#drag = null;
    this.scroller.classList.remove('resizing');
  }

  #startResize(event, column) {
    this.#drag = { resize: true, column, x: event.clientX, width: this.#width(column) };
    this.scroller.classList.add('resizing');
    this.scroller.setPointerCapture(event.pointerId);
  }

  #onDoubleClick(event) {
    if (event.target === this.area || !this.#data) return;
    const at = this.#at(event);
    // The pointer is captured while it's down, so the double click isn't on the handle itself.
    const edge = this.#left.findIndex((x, i) => i > 0 && Math.abs(event.clientX - this.#xOf(x)) <= 4);
    if (at.area === 'head' && edge > 0) {
      delete this.#widths[edge - 1];
      this.#fitColumns();
      this.#remember({ widths: this.#widths });
      this.#changed();
    } else if (!at.beyond && !at.scrollbar && (at.area === 'cell' || (at.area === 'head' && this.#header))) {
      if (!event.target.closest('.table-sort')) this.#edit();
    }
  }

  #xOf(across) {
    return this.scroller.getBoundingClientRect().left + this.#numbers - this.scroller.scrollLeft + across;
  }

  async #onContextMenu(event) {
    if (event.target === this.area && this.#editor) return; // the browser's own, for text
    event.preventDefault();
    if (!this.#data) return;
    const typed = event.target === this.area; // the menu key
    const at = typed
      ? { area: this.#cursor.row < 0 ? 'head' : 'cell', row: this.#cursor.row, column: this.#cursor.column, beyond: false }
      : this.#at(event);
    if (at.scrollbar || at.area === 'corner') return;
    this.#leaveEditor();
    this.focus(); // the menu gives it back
    if (at.area === 'head') at.row = this.#header ? -1 : 0;
    const { top, bottom, left, right } = this.#range;
    const inside =
      (at.area === 'number' || (at.column >= left && at.column <= right)) && (at.area === 'head' || (at.row >= top && at.row <= bottom));
    if (!at.beyond && !inside) this.#extendTo(at, false);
    const act = await showMenu({ anchor: { x: event.clientX, y: event.clientY }, items: this.#menu(at) });
    act?.();
  }

  #menu({ area, row: view, column, beyond }) {
    const range = this.#range;
    const items = [];
    const add = (label, value, more = {}) => items.push({ label, value, ...more });
    const locked = Boolean(this.#locked);
    if (beyond) {
      if (locked) return [{ label: this.#locked, disabled: true }];
      add('Add a row at the end', () => this.#insertRow(this.#data.total, this.#count));
      if (this.#columns) add('Add a column at the end', () => this.#insertColumn(this.#columns));
      return items;
    }
    const head = area === 'head';
    if (head) {
      add('Copy column', () => {
        this.#selectRange(this.#header ? -1 : 0, column, this.#count - 1, column);
        this.#copy();
      });
    } else {
      add('Copy', () => this.#copy(), { detail: 'Ctrl+C' });
    }
    if (!locked) {
      if (!head) {
        const row = this.#sourceOf(view);
        const rows = [];
        // With a whole column selected, it's about the row under the pointer.
        const some = range.top > 0 || range.bottom < this.#count - 1;
        for (let at = Math.max(0, range.top); some && at <= range.bottom; at++) rows.push(this.#sourceOf(at));
        if (!some) rows.push(row);
        add('Insert row above', () => this.#insertRow(row, view), { separatorBefore: true });
        add('Insert row below', () => this.#insertRow(row + 1, view + 1));
        if (rows.length <= MAX_PASTE) {
          add(rows.length > 1 ? `Delete ${count(rows.length)} rows` : 'Delete row', () => this.#deleteRows(rows));
        }
      } else if (this.#header) {
        add('Insert row below', () => this.#insertRow(1, 0), { separatorBefore: true });
      }
      if (area !== 'number') {
        // The same when a whole row is.
        const some = !head && (range.left > 0 || range.right < this.#columns - 1);
        const [from, to] = some ? [range.left, range.right] : [column, column];
        add('Insert column left', () => this.#insertColumn(column), { separatorBefore: true });
        add('Insert column right', () => this.#insertColumn(column + 1));
        add(to > from ? `Delete ${to - from + 1} columns` : 'Delete column', () => this.#deleteColumns(from, to));
      }
    }
    if (area !== 'number') {
      const off = this.#data.all ? {} : { disabled: true, detail: 'too big' };
      add('Sort ascending', () => this.#sortBy(column, false), { separatorBefore: true, ...off });
      add('Sort descending', () => this.#sortBy(column, true), off);
      if (this.#sort) add("Don't sort", () => this.#sortBy(null));
    }
    return items;
  }

  #listen() {
    const { scroller, area } = this;
    scroller.addEventListener('scroll', () => this.#draw(), { passive: true });
    // Keeps the focus in the text field.
    scroller.addEventListener('mousedown', (event) => {
      if (event.target !== area && !(event.target === scroller && this.#at(event).scrollbar)) event.preventDefault();
    });
    scroller.addEventListener('pointerdown', (event) => this.#onPointerDown(event));
    scroller.addEventListener('pointermove', (event) => this.#onPointerMove(event));
    scroller.addEventListener('pointerup', () => this.#onPointerUp());
    scroller.addEventListener('pointercancel', () => this.#onPointerUp());
    scroller.addEventListener('dblclick', (event) => this.#onDoubleClick(event));
    scroller.addEventListener('contextmenu', (event) => this.#onContextMenu(event));
    scroller.addEventListener('pointerover', (event) => {
      const node = event.target.closest?.('.table-cell');
      if (!node || node.dataset.row === undefined) return;
      const text = this.#row(Number(node.dataset.row))?.[Number(node.dataset.column)] ?? '';
      const whole = node.scrollWidth <= node.clientWidth && text.length <= MAX_SHOWN && !/[\r\n]/.test(text);
      const tip = whole ? '' : text.length > MAX_TIP ? `${text.slice(0, MAX_TIP)}…` : text;
      node.title = isAddress(text) ? `${tip || text}\nCtrl+click copies it` : tip;
    });

    area.addEventListener('keydown', (event) => this.#onKeyDown(event));
    area.addEventListener('blur', () => {
      // An editor that isn't sure of its cell stays open: only Enter saves it.
      if (this.#editor && !this.#editor.lost) this.#saveEditor();
    });
    area.addEventListener('compositionstart', () => {
      if (!this.#editor) this.#edit({ typed: true, value: '' });
    });
    area.addEventListener('input', () => {
      if (!this.#editor) this.#edit({ typed: true, value: '' });
      this.#sizeEditor();
    });
    area.addEventListener('paste', (event) => {
      if (this.#editor) return;
      event.preventDefault();
      this.#paste(event.clipboardData.getData('text/plain'));
    });
  }

  // ---- tools

  #makeTools() {
    this.summary = el('span', 'table-summary');

    this.filter = el('input', 'text-input table-filter');
    this.filter.type = 'search';
    this.filter.placeholder = 'Filter rows';
    this.filter.setAttribute('aria-label', 'Filter rows');
    this.filter.spellcheck = false;
    this.filterBox = el('span', 'table-filter-box'); // a disabled field shows no tooltip itself
    this.filterBox.append(this.filter);
    const apply = () => {
      clearTimeout(this.#filterTimer);
      if (this.#gone || this.#filter === this.filter.value || !this.#data?.all) return;
      this.#rearrange(() => {
        this.#filter = this.filter.value;
      });
    };
    this.filter.addEventListener('input', () => {
      clearTimeout(this.#filterTimer);
      this.#filterTimer = setTimeout(apply, (this.#data?.all?.length ?? 0) > 5000 ? 250 : 60);
    });
    this.filter.addEventListener('keydown', (event) => {
      if (event.isComposing) return;
      if (event.key === 'Escape' && this.filter.value) this.filter.value = '';
      else if (!['Escape', 'Enter', 'ArrowDown'].includes(event.key)) return;
      event.preventDefault();
      event.stopPropagation();
      apply();
      if (event.key !== 'Escape' || !this.#filter) this.focus();
      if (event.key !== 'Escape') this.#select(0, this.#cursor.column);
    });

    this.headerToggle = button('link-button table-toggle', 'Header', '', () => {
      this.#rearrange(() => {
        this.#header = !this.#header;
      });
      this.#remember({ header: this.#header });
      this.#fitColumns();
      this.#changed();
    });

    this.delimiters = el('select', 'table-delimiter');
    this.delimiters.title = 'What separates the cells';
    this.delimiters.setAttribute('aria-label', 'What separates the cells');
    for (const [value, name] of [['', 'Auto'], ...Object.entries(DELIMITERS)]) {
      const option = el('option', '', name);
      option.value = value;
      this.delimiters.append(option);
    }
    this.delimiters.value = this.#delimiter ?? '';
    this.delimiters.addEventListener('change', () => {
      this.#leaveEditor();
      this.#delimiter = this.delimiters.value || null;
      this.#sort = null;
      this.#widths = {};
      this.#remember({ delimiter: this.#delimiter, widths: {} });
      this.#reload();
    });
    return [this.summary, this.filterBox, this.headerToggle, this.delimiters];
  }

  #refreshTools() {
    const data = this.#data;
    const total = data ? Math.max(0, data.total - this.#first) : 0;
    const rows = this.#filter ? `${count(this.#count)} of ${count(total)}` : count(total);
    this.summary.textContent = data ? `${rows} ${total === 1 ? 'row' : 'rows'} × ${plural(data.columns, 'column')}` : '';
    this.filter.disabled = !data?.all;
    const loaded = !data || data.all;
    setTip(
      this.filterBox,
      loaded
        ? 'Show only the rows with these words (Ctrl+F)'
        : 'Not for a table this big: only a part of it is loaded. The same goes for sorting.',
    );
    this.headerToggle.setAttribute('aria-pressed', String(this.#header));
    setTip(this.headerToggle, this.#header ? 'The first row is a header: it stays on top' : 'The first row is a row like the others');
    const found = data && !data.asked ? DELIMITERS[data.delimiter] : '';
    this.delimiters.options[0].textContent = found ? `Auto: ${found.toLowerCase()}` : 'Auto';
    const why = this.#doc.readOnly || data?.readOnly;
    this.note.textContent = why ? `Read-only: ${why}.` : '';
    this.note.hidden = !why;
    if (!this.#editor) this.area.readOnly = Boolean(this.#locked);
  }

  // ---- columns

  #width(column) {
    return this.#widths[column] ?? this.#auto[column] ?? MIN_WIDTH;
  }

  /** Widths that fit the first rows. */
  #fitColumns() {
    const { columns, all, pages, delimiter } = this.#data;
    const sample = (all ?? pages.get(Math.min(...pages.keys())) ?? []).slice(0, SAMPLE);
    this.#auto = [];
    this.#numeric = [];
    for (let column = 0; column < columns; column++) {
      const texts = sample.map((row) => display((row[column] ?? '').slice(0, MAX_SHOWN)));
      const body = texts.slice(this.#first).filter(Boolean);
      this.#numeric.push(body.length > 0 && body.every((text) => toNumber(text, delimiter === ';') !== null));
      // The longest few: measuring them all takes long in a wide table.
      const longest = [...body].sort((a, b) => b.length - a.length).slice(0, 5);
      this.#auto.push(Math.max(this.#fit(this.#header ? texts[0] : '', true), ...longest.map((text) => this.#fit(text))));
    }
  }

  /** How wide a column has to be for `text`. A header is bold, and has its sort button. */
  #fit(text, head = false) {
    const width = textWidth(display(text ?? '')) * (head ? 1.06 : 1) + (head && text ? 40 : 20);
    return clamp(Math.ceil(width), MIN_WIDTH, MAX_WIDTH);
  }

  #columnAt(across) {
    let [low, high] = [0, Math.max(0, this.#columns - 1)];
    while (low < high) {
      const middle = Math.ceil((low + high) / 2);
      if (this.#left[middle] <= across) low = middle;
      else high = middle - 1;
    }
    return low;
  }

  // ---- drawing

  /** The rows, their order or the columns changed. */
  #changed() {
    if (this.#gone) return;
    this.#version++;
    const total = this.#count;
    this.#left = [0];
    for (let column = 0; column < this.#columns; column++) this.#left.push(this.#left[column] + this.#width(column));
    this.#numbers = Math.max(38, String(this.#data?.total ?? 0).length * 7.5 + 20);
    this.canvas.style.width = `${this.#numbers + this.#left[this.#columns] + 1}px`;
    this.canvas.style.height = `${HEAD + Math.min(total * ROW, MAX_HEIGHT)}px`;
    for (const end of [this.#cursor, this.#anchor]) {
      end.row = this.#clampRow(end.row);
      end.column = clamp(end.column, 0, Math.max(0, this.#columns - 1));
    }
    this.scroller.setAttribute('aria-rowcount', String(this.#data?.total ?? 0));
    this.scroller.setAttribute('aria-colcount', String(this.#columns));
    this.empty.hidden = !this.#data || total > 0;
    this.empty.textContent = this.#filter
      ? `No row has “${this.#filter}”.`
      : this.#data?.total
        ? 'No rows under the header.'
        : `This file is empty.${this.#locked ? '' : ' A right-click adds a row.'}`;
    this.head.hidden = !this.#columns;
    this.#refreshTools();
    this.#draw();
  }

  #draw() {
    if (this.#frame || this.#gone) return;
    this.#frame = requestAnimationFrame(() => {
      this.#frame = 0;
      this.#render();
    });
  }

  /**
   * How far the rows are scrolled, in px. A very long table is higher than an element can be;
   * its scrollbar then goes in bigger steps.
   */
  #offset() {
    const full = this.#count * ROW;
    const { scrollTop, clientHeight } = this.scroller;
    if (full <= MAX_HEIGHT) return scrollTop;
    const view = clientHeight - HEAD;
    return (scrollTop * (full - view)) / (MAX_HEIGHT - view);
  }

  #scrollTo(offset) {
    const full = this.#count * ROW;
    const view = this.scroller.clientHeight - HEAD;
    this.scroller.scrollTop = full <= MAX_HEIGHT ? offset : (offset * (MAX_HEIGHT - view)) / (full - view);
  }

  /** The view rows to draw: { from, to }, without `to`. */
  #rowsInView() {
    const offset = this.#offset();
    const height = this.scroller.clientHeight - HEAD;
    const to = Math.min(this.#count, Math.ceil((offset + height) / ROW) + EXTRA);
    return { from: clamp(Math.floor(offset / ROW) - EXTRA, 0, Math.max(0, to - 1)), to };
  }

  /** Where a row is in the canvas. */
  #topOf(view) {
    return HEAD + view * ROW - this.#offset() + this.scroller.scrollTop;
  }

  #render() {
    const data = this.#data;
    const { clientWidth, clientHeight, scrollLeft } = this.scroller;
    if (!data || !clientHeight) return;
    const { from, to } = this.#rowsInView();
    const first = Math.max(0, this.#columnAt(scrollLeft) - 1);
    const last = Math.min(this.#columns, this.#columnAt(scrollLeft + clientWidth) + 2);
    const drawn = `${this.#version}|${first}|${last}`;
    if (drawn !== this.#drawn) {
      this.#drawn = drawn;
      this.#firstColumn = first;
      for (const { node } of this.#rows.values()) node.remove();
      this.#rows.clear();
      this.#renderHead(first, last);
    }
    for (const [view, { node }] of this.#rows) {
      if (view >= from && view < to) continue;
      node.remove();
      this.#rows.delete(view);
    }
    const news = [];
    for (let view = from; view < to; view++) {
      if (this.#rows.has(view)) continue;
      const row = this.#makeRow(view, first, last);
      this.#rows.set(view, row);
      news.push(row.node);
    }
    this.canvas.append(...news);
    for (const [view, { node }] of this.#rows) node.style.top = `${this.#topOf(view)}px`;
    this.#paint();
    this.#placeEditor();
    this.#fetch();
  }

  #place(node, column) {
    node.style.left = `${this.#numbers + this.#left[column]}px`;
    node.style.width = `${this.#width(column)}px`;
    node.dataset.column = String(column);
  }

  #renderHead(first, last) {
    const corner = el('div', 'table-number table-corner');
    corner.style.width = `${this.#numbers}px`;
    corner.title = 'Select everything';
    const names = this.#header ? this.#row(0) : null;
    this.#headCells = [];
    const handles = [];
    for (let column = first; column < last; column++) {
      const name = names?.[column] ?? '';
      const node = el('div', 'table-cell table-name');
      node.setAttribute('role', 'columnheader');
      this.#place(node, column);
      if (this.#header) node.dataset.row = '0';
      // Without a name of its own, its letter.
      node.append(el('span', name ? 'table-label' : 'table-label unnamed', name ? display(name) : columnName(column)));
      if (this.#data.all) {
        const down = this.#sort?.column === column ? this.#sort.down : null;
        const next = down === null ? 'Sort ascending' : down ? "Don't sort" : 'Sort descending';
        const sort = button(`table-sort${down === null ? '' : down ? ' down' : ' up'}`, '', next, () =>
          this.#sortBy(down === true ? null : column, down === false),
        );
        sort.tabIndex = -1;
        sort.setAttribute('aria-label', next);
        const svg = icon('chevron', 'table-sort-svg');
        if (svg) sort.append(svg);
        node.append(sort);
        if (down !== null) node.setAttribute('aria-sort', down ? 'descending' : 'ascending');
      }
      const handle = el('span', 'table-resize');
      handle.dataset.column = String(column);
      handle.style.left = `${this.#numbers + this.#left[column + 1] - 4}px`;
      handles.push(handle);
      this.#headCells.push(node);
    }
    this.head.replaceChildren(corner, ...this.#headCells, ...handles);
  }

  #makeRow(view, first, last) {
    const source = this.#sourceOf(view);
    const row = this.#row(source);
    const node = el('div', row ? 'table-row' : 'table-row loading');
    node.setAttribute('role', 'row');
    node.setAttribute('aria-rowindex', String(source + 1));
    const number = el('div', 'table-number', String(source - this.#first + 1));
    number.style.width = `${this.#numbers}px`;
    const made = [];
    for (let column = first; column < last; column++) {
      const text = row ? (row[column] ?? '') : '…';
      const cell = el('div', 'table-cell', display(text));
      cell.setAttribute('role', 'gridcell');
      if (this.#numeric[column]) cell.classList.add('numeric');
      if (row && isAddress(text)) cell.classList.add('address');
      cell.dataset.row = String(source);
      this.#place(cell, column);
      made.push(cell);
    }
    node.append(number, ...made);
    return { node, number, cells: made };
  }

  /** Marks the selection on what's drawn. */
  #paint() {
    const { top, bottom, left, right } = this.#range;
    const { row: at, column: on } = this.#cursor;
    const several = top !== bottom || left !== right;
    const mark = (view, nodes) => {
      nodes.forEach((node, i) => {
        const column = this.#firstColumn + i;
        const inside = view >= top && view <= bottom && column >= left && column <= right;
        node.classList.toggle('selected', inside && several);
        node.classList.toggle('cursor', view === at && column === on);
        node.setAttribute('aria-selected', String(inside));
      });
    };
    for (const [view, { number, cells: nodes }] of this.#rows) {
      mark(view, nodes);
      number.classList.toggle('active', view >= top && view <= bottom);
    }
    if (this.#header) mark(-1, this.#headCells);
    this.#headCells.forEach((node, i) => {
      const column = this.#firstColumn + i;
      node.classList.toggle('active', column >= left && column <= right);
    });
    const name = (this.#header && this.#text(-1, on)) || columnName(on);
    const label = this.#data ? `${name}, ${at < 0 ? 'header' : `row ${this.#sourceOf(at) - this.#first + 1}`}: ${display(this.#text(at, on))}` : '';
    if (this.area.getAttribute('aria-label') !== label) this.area.setAttribute('aria-label', label);
  }

  /** The text field goes with its cell, also when nobody sees it: input methods open next to it. */
  #placeEditor() {
    const view = this.#editor ? (this.#viewOf(this.#editor.row) ?? 0) : this.#cursor.row;
    const column = this.#editor ? this.#editor.column : this.#cursor.column;
    const left = this.#editor?.left ?? this.#numbers + (this.#left[column] ?? 0);
    const { style } = this.area;
    this.area.classList.toggle('in-head', view < 0);
    if (!this.#editor) style.width = `${this.#width(column)}px`;
    style.left = view < 0 ? 'auto' : `${left}px`;
    style.marginLeft = view < 0 ? `${left}px` : '0';
    style.top = view < 0 ? '0' : `${this.#topOf(view)}px`;
  }
}
