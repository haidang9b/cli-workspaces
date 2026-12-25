// The documents open in the Files view: the strip that lists them, which viewer
// shows each, saving, and what happens when a file changes on disk meanwhile.
//
// Saving never writes over a change it hasn't seen: the backend compares the
// file's stamp first, and a document that lost that race waits for the user.

import { CodeView, colorize } from './codeview.js';
import { createDiagram } from './diagram.js';
import { confirmDialog, showMenu } from './dialogs.js';
import { askFocus } from './focus.js';
import { icon } from './icons.js';
import { createPage } from './markdown.js';
import { createHtmlPage, createImage, createImageCompare, createMedia, createPdf } from './media.js';
import { createNotebook, isNotebook } from './notebook.js';
import { button, el, steady } from './reviewparts.js';
import { createTable } from './tableview.js';
import { setTip } from './tooltip.js';

const SAVE_DELAY = 1000; // ms after the last key
const BLAME_DELAY = 250;
const UNDO_STEPS = 50;
const UNDO_SIZE = 20_000_000; // characters, all steps together
const BIG_PAGE = 600 * 1024; // a longer Markdown file opens as text
const STORAGE = 'cliws.files.';
const WINDOWS = navigator.platform.startsWith('Win');
const SHELL_SCRIPT = /\.(sh|bash|zsh|ksh|bats)$|^\.(bashrc|bash_profile|profile|zshrc|zshenv|zprofile)$/i;

/**
 * Files shown as something other than text. `only`: never as text. `text`: as text at first.
 * `reads`: it reads the file itself, so it can show one that is too big for the editor.
 */
const TYPES = [
  { name: 'markdown', test: /\.(md|markdown|mdown|mkd)$/i, create: createPage, label: 'Page' },
  { name: 'diagram', test: /\.(mmd|mermaid)$/i, create: createDiagram, label: 'Diagram' },
  { name: 'notebook', test: /\.ipynb$/i, create: createNotebook, label: 'Notebook' },
  { name: 'html', test: /\.x?html?$/i, create: createHtmlPage, label: 'Page', text: true },
  { name: 'table', test: /\.(csv|tsv|tab)$/i, create: createTable, label: 'Table', reads: true },
  { name: 'svg', test: /\.svg$/i, create: createImage, label: 'Image', compare: true, reads: true },
  { name: 'image', test: /\.(png|jpe?g|gif|webp|bmp|ico|avif)$/i, create: createImage, only: true, compare: true, reads: true },
  { name: 'pdf', test: /\.pdf$/i, create: createPdf, only: true, reads: true },
  { name: 'media', test: /\.(mp3|wav|ogg|oga|m4a|aac|flac|opus|weba|mp4|m4v|mov|webm|mkv|avi|ogv)$/i, create: createMedia, only: true, reads: true },
];

function errorText(err) {
  if (typeof err === 'string') return err;
  return err?.message || String(err ?? 'Something went wrong.');
}

export function recall(key, fallback) {
  try {
    return JSON.parse(localStorage.getItem(STORAGE + key)) ?? fallback;
  } catch {
    return fallback;
  }
}

export function remember(key, value) {
  try {
    localStorage.setItem(STORAGE + key, JSON.stringify(value));
  } catch {
    // Not remembered, then.
  }
}

/** "2 minutes ago", for the line about a commit. */
function age(seconds) {
  const units = [
    ['year', 31536000],
    ['month', 2592000],
    ['day', 86400],
    ['hour', 3600],
    ['minute', 60],
  ];
  const past = Date.now() / 1000 - seconds;
  const [unit, size] = units.find(([, length]) => past >= length) ?? [null, 1];
  if (!unit) return 'just now';
  const n = Math.floor(past / size);
  return `${n} ${unit}${n === 1 ? '' : 's'} ago`;
}

function sizeText(bytes) {
  if (bytes < 1024) return `${bytes} bytes`;
  const mb = bytes / (1024 * 1024);
  return mb < 1 ? `${Math.round(bytes / 1024)} KB` : `${mb.toFixed(mb < 10 ? 1 : 0)} MB`;
}

/** A file that is open. Viewers get this object as their `doc`. */
class Doc {
  constructor(dir, path, read) {
    this.dir = dir;
    this.path = path;
    this.name = path.split('/').pop();
    this.type = TYPES.find((type) => type.test.test(this.name)) ?? null;
    this.model = null; // Monaco's, once it was shown as text
    this.savedVersion = 0; // the model's version that is on disk
    this.viewState = null;
    this.viewers = new Map(); // 'page' | 'compare' -> viewer
    // The text before each edit made on a page, and what undoing took back. The editor has its own.
    this.past = [];
    this.future = [];
    this.changes = false; // compared with the last commit
    this.conflict = null; // { gone, text, stamp, kept, comparing }
    this.gone = false; // deleted on disk, without edits here
    this.saving = null;
    this.undoing = null; // the last Ctrl+Z on a page
    this.timer = 0;
    this.closed = false;
    this.cursor = { line: 1, column: 1 };
    this.take(read);
    const big = this.type?.name === 'markdown' && read.size > BIG_PAGE;
    const wantsText =
      this.type?.text || big || (this.type?.name === 'markdown' && recall('markdown', 'page') === 'text');
    const broken = this.type?.name === 'notebook' && read.kind === 'text' && !isNotebook(read.text);
    this.mode = this.type && !broken && !(wantsText && this.isText) ? 'page' : 'text';
  }

  /** What the file is now, as the backend read it. */
  take(read) {
    this.file = read.file;
    this.stamp = read.stamp;
    this.size = read.size;
    this.kind = read.kind;
    this.bom = read.bom;
    this.readOnly = read.readOnly;
    this.base = read.text ?? ''; // the text on disk
    this.mixed = read.eol === 'mixed' && !this.readOnly;
    // A file with one line at most has no line ending yet: it gets the usual one.
    this.eol = read.eol === 'none' ? (WINDOWS && !SHELL_SCRIPT.test(this.name) ? 'crlf' : 'lf') : read.eol;
    if (!this.model) this.content = this.base;
  }

  get isText() {
    return this.kind === 'text';
  }

  get text() {
    return this.model ? this.model.getValue() : this.content;
  }

  /**
   * Why it can't be edited now, or null. The editor would make mixed line endings
   * the same; a page changes only its own lines.
   */
  get locked() {
    return this.readOnly ?? (this.mixed && this.model ? 'as text you can choose what happens to its line endings' : null);
  }

  /** A page is writing the file itself just now. */
  get writing() {
    return [...this.viewers.values()].some((viewer) => viewer.writing);
  }

  /** Something typed on a page, not in the file's text yet: a block, a cell. */
  get typing() {
    return [...this.viewers.values()].some((viewer) => viewer.editing);
  }

  /** Take it into the text. False when that isn't possible. */
  async commit() {
    const answers = await Promise.all([...this.viewers.values()].map((viewer) => viewer.commit?.() ?? true));
    return !answers.includes(false);
  }

  get dirty() {
    if (!this.isText) return false;
    return this.model ? this.model.getAlternativeVersionId() !== this.savedVersion : this.content !== this.base;
  }

  /** Another string whenever the text or the file changes. */
  get version() {
    return `${this.stamp}|${this.model ? this.model.getAlternativeVersionId() : this.content.length}|${this.edits ?? 0}`;
  }
}

/**
 * `host`: what files.js provides:
 *   message(text, tone), copy(text, what)
 *   changed()              another document is on show, or none
 *   inRepo()               whether the directory is in a repository
 *   comment(doc, lines, body)  keep a review comment
 *   showCommit(id)         open a commit in History
 */
export class Documents {
  #api;
  #host;
  #dir = null;
  #sets = new Map(); // directory -> { open: [Doc], active: Doc | null }
  #code;
  #paintStrip; // #drawStrip, when no click would get lost
  #told = 0; // how many unsaved documents the backend knows of
  #blameTimer = 0;
  #blames = new Map();
  #paintSeq = 0;

  constructor({ api, host, fontSize }) {
    this.#api = api;
    this.#host = host;
    this.#code = new CodeView({
      options: { fontSize, wordWrap: recall('wordWrap', true), minimap: recall('minimap', false) },
      on: {
        edited: (doc) => this.#edited(doc),
        blurred: (doc) => this.save(doc),
        cursor: (doc, cursor) => this.#moved(doc, cursor),
        menu: (doc, at) => this.#textMenu(doc, at),
      },
    });

    this.element = el('div', 'documents');
    this.strip = el('div', 'doc-strip');
    this.strip.setAttribute('role', 'tablist');
    this.strip.setAttribute('aria-label', 'Open documents');
    this.#paintStrip = steady(this.strip, () => this.#drawStrip());
    this.bar = el('div', 'doc-bar');
    this.path = el('span', 'doc-path');
    this.tools = el('span', 'doc-tools');
    this.state = button('link-button doc-state', 'Not saved', 'Show what happened', () => this.#showConflict());
    this.pageButton = button('segment', 'Page', null, () => this.#setMode('page'));
    this.textButton = button('segment', 'Text', null, () => this.#setMode('text'));
    this.modes = el('span', 'segments');
    this.modes.append(this.pageButton, this.textButton);
    this.changesButton = button('link-button doc-changes', 'Changes', 'Compare with the last commit', () => this.#toggleChanges());
    this.more = button('icon-button', null, 'More', () => this.#moreMenu());
    this.more.setAttribute('aria-label', 'More');
    this.more.append(icon('more', 'button-svg'));
    this.bar.append(this.path, this.state, this.tools, this.changesButton, this.modes, this.more);
    this.banner = el('div', 'doc-banner');
    this.banner.setAttribute('role', 'alert');
    this.writing = el('div', 'doc-comment');
    this.writing.hidden = true;
    this.body = el('div', 'doc-body');
    this.note = el('div', 'review-empty doc-note');
    this.body.append(this.#code.element, this.note);
    this.foot = el('div', 'doc-foot');
    this.blame = button('link-button doc-blame', '', 'Show this commit in History', () => {
      if (this.blame.dataset.id) this.#host.showCommit(this.blame.dataset.id);
    });
    this.where = el('span', 'doc-where');
    this.foot.append(this.blame, this.where);
    this.element.append(this.strip, this.bar, this.banner, this.writing, this.body, this.foot);

    this.strip.addEventListener('mousedown', (event) => {
      if (event.button === 1) event.preventDefault(); // no autoscroll
    });
    this.strip.addEventListener('click', (event) => {
      const doc = this.#docAt(event.target);
      if (!doc) return;
      if (event.target.closest('.doc-close')) this.close(doc);
      else this.#activate(doc, { focus: true });
    });
    this.strip.addEventListener('auxclick', (event) => {
      const doc = this.#docAt(event.target);
      if (doc && event.button === 1) this.close(doc);
    });
    // Typing in a page's own editor counts as unsaved, also before it's in the text.
    this.body.addEventListener('input', () => this.#tellUnsaved());
    this.body.addEventListener('focusout', () => setTimeout(() => this.#tellUnsaved()));
    this.element.hidden = true; // until something is open
  }

  get active() {
    return this.#set()?.active ?? null;
  }

  #set() {
    if (this.#dir === null) return null;
    if (!this.#sets.has(this.#dir)) this.#sets.set(this.#dir, { open: [], active: null });
    return this.#sets.get(this.#dir);
  }

  #docAt(target) {
    const tab = target instanceof Element ? target.closest('.doc-tab') : null;
    return tab ? (this.#set().open.find((doc) => doc.path === tab.dataset.path) ?? null) : null;
  }

  *#all() {
    for (const { open } of this.#sets.values()) yield* open;
  }

  setDir(dir) {
    if (dir === this.#dir) return;
    this.#dir = dir;
    this.#closeComment();
    this.#paint();
  }

  setFontSize(fontSize) {
    this.#code.setOptions({ fontSize });
  }

  // -------------------------------------------------------------------------
  // Opening and closing

  /** Open a file, or show it if it's open. `line`, `column`: as text, at that place. `anchor`: a heading of a page. */
  async open(path, { line = null, column = null, anchor = '', changes = false, focus = true } = {}) {
    const mayFocus = askFocus();
    const dir = this.#dir;
    const set = this.#set();
    const find = () => set.open.find((doc) => doc.path === path);
    let doc = find();
    if (!doc) {
      let read;
      try {
        read = await this.#api.fileRead(dir, path);
      } catch (err) {
        this.#host.message(errorText(err), 'bad');
        return;
      }
      doc = find();
      if (!doc) {
        doc = new Doc(dir, path, read);
        const at = set.open.indexOf(set.active);
        set.open.splice(at + 1, 0, doc);
      }
    }
    if (line !== null && doc.isText) {
      doc.mode = 'text';
      doc.changes = false;
      doc.goTo = { lineNumber: line, column: column ?? 1 };
    } else if (anchor && doc.type?.name === 'markdown' && doc.isText) {
      doc.mode = 'page';
      doc.changes = false;
      doc.anchor = anchor;
    }
    if (changes) doc.changes = true;
    if (dir === this.#dir) this.#activate(doc, { focus: focus && mayFocus() });
    else set.active = doc;
  }

  #activate(doc, { focus = false } = {}) {
    const set = this.#set();
    if (set.active && set.active !== doc) {
      this.finish(set.active);
      this.#closeComment();
    }
    set.active = doc;
    this.#paint({ focus });
  }

  /** Close a document. Its edits are saved first; if they can't be, it asks. */
  async close(doc) {
    const done = await this.finish(doc);
    if (doc.closed) return;
    if (!done) {
      const ok = await confirmDialog({
        title: `Close ${doc.name}`,
        message: `Your edits in ${doc.path} aren't saved. Closing it throws them away.`,
        confirmLabel: 'Close without saving',
        danger: true,
      });
      if (!ok || doc.closed) return;
    }
    this.#discard(doc);
  }

  #discard(doc) {
    const set = this.#sets.get(doc.dir);
    const at = set.open.indexOf(doc);
    if (at < 0) return;
    clearTimeout(doc.timer);
    doc.closed = true;
    set.open.splice(at, 1);
    for (const viewer of doc.viewers.values()) {
      viewer.destroy();
      viewer.element.remove();
    }
    this.#code.drop(doc);
    if (set.active === doc) {
      set.active = set.open[at] ?? set.open[at - 1] ?? null;
      this.#closeComment();
    }
    this.#tellUnsaved();
    if (doc.dir === this.#dir) this.#paint();
  }

  /** Files were renamed or moved in the tree: their documents go along. */
  async renamed(from, to) {
    const set = this.#set();
    const dir = this.#dir;
    for (const doc of set.open.filter((one) => one.path === from || one.path.startsWith(`${from}/`))) {
      const path = to + doc.path.slice(from.length);
      const active = set.active === doc;
      const { mode } = doc;
      const at = set.open.indexOf(doc);
      this.#discard(doc);
      try {
        const next = new Doc(dir, path, await this.#api.fileRead(dir, path));
        if (next.type || mode === 'text') next.mode = next.type?.only ? 'page' : mode;
        set.open.splice(at, 0, next);
        if (active) set.active = next;
      } catch (err) {
        this.#host.message(errorText(err), 'bad');
      }
    }
    if (dir === this.#dir) this.#paint();
  }

  /** Save what is open under `path`, before it's moved. True when that worked. */
  async settle(path) {
    const docs = this.#set().open.filter((doc) => doc.path === path || doc.path.startsWith(`${path}/`));
    return !(await Promise.all(docs.map((doc) => this.finish(doc)))).includes(false);
  }

  /** The files under `path` are in the Recycle Bin. */
  removed(path) {
    for (const doc of [...this.#set().open]) {
      if (doc.path === path || doc.path.startsWith(`${path}/`)) this.#discard(doc);
    }
  }

  // -------------------------------------------------------------------------
  // Editing and saving

  #edited(doc) {
    if (doc.loading) return;
    if (!doc.putting) this.#forget(doc); // typed as text: the steps on the page don't fit anymore
    doc.gone = false;
    clearTimeout(doc.timer);
    if (doc.dirty) doc.timer = setTimeout(() => this.save(doc), SAVE_DELAY);
    this.#tellUnsaved();
    this.#paintStrip();
  }

  #tellUnsaved() {
    let count = 0;
    for (const doc of this.#all()) if (doc.dirty || doc.typing) count++;
    if (count === this.#told) return;
    this.#told = count;
    this.#api.filesUnsaved(count).catch((err) => console.warn('unsaved', err));
  }

  /** The new text of a document, from a viewer. */
  async #edit(doc, text) {
    if (doc.locked) {
      this.#host.message(`${doc.name} can't be changed: ${doc.locked}`, 'warn');
      return;
    }
    this.#step(doc, doc.text);
    await this.#put(doc, text);
  }

  async #put(doc, text) {
    doc.putting = true;
    try {
      if (doc.model) {
        this.#code.replace(doc, text);
      } else {
        doc.content = text;
        doc.edits = (doc.edits ?? 0) + 1;
        this.#edited(doc);
      }
    } finally {
      doc.putting = false;
    }
    // A table reads the file, so it waits for the save.
    if (doc.type?.name !== 'table') this.#updateViewer(doc);
    await this.save(doc);
    this.#updateViewer(doc);
  }

  /** Remember the text from before an edit on a page. */
  #step(doc, before) {
    doc.past.push(before);
    doc.future = [];
    let size = doc.past.reduce((sum, text) => sum + text.length, 0);
    while (doc.past.length > UNDO_STEPS || (size > UNDO_SIZE && doc.past.length > 1)) size -= doc.past.shift().length;
  }

  #forget(doc) {
    doc.past = [];
    doc.future = [];
  }

  /**
   * Take back the last edit made on a page, or make it again. False when the key isn't for
   * the page: in a text field, or in the editor, which has its own.
   */
  undo(target, again) {
    const doc = this.active;
    if (!doc || doc.mode !== 'page' || !this.body.contains(target)) return false;
    const field = target.closest('textarea, input:not([type="checkbox"])');
    if (field && !field.matches('.table-editor:not(.editing)')) return false;
    // One after the other: the edit to take back may still be on its way into the file.
    const step = () => this.#undo(doc, again).catch((err) => this.#host.message(errorText(err), 'bad'));
    doc.undoing = (doc.undoing ?? Promise.resolve()).then(step);
    return true;
  }

  async #undo(doc, again) {
    if (!(await doc.commit()) || doc.closed) return;
    const [from, to] = again ? [doc.future, doc.past] : [doc.past, doc.future];
    if (!from.length || doc.locked || doc.conflict) return;
    to.push(doc.text);
    const put = this.#put(doc, from.pop());
    // The block that had the focus was drawn anew: keep the keys on the page.
    if (doc === this.active && !this.body.contains(document.activeElement)) this.focus();
    await put;
  }

  /** The text on disk is the document's now. */
  #load(doc, read) {
    doc.loading = true;
    try {
      const { model } = doc;
      doc.take(read);
      this.#forget(doc);
      doc.conflict = null;
      doc.gone = false;
      if (model && read.kind === 'text') {
        this.#code.replace(doc, read.text, read.eol);
        doc.savedVersion = model.getAlternativeVersionId();
      } else {
        doc.edits = (doc.edits ?? 0) + 1;
      }
    } finally {
      doc.loading = false;
    }
    this.#tellUnsaved();
  }

  /** Save a document's edits, if it has any and nothing stands in the way. */
  save(doc, { overwrite = false } = {}) {
    clearTimeout(doc.timer);
    if (doc.closed || !doc.isText || doc.readOnly) return Promise.resolve();
    if (doc.saving) return doc.saving.then(() => this.save(doc, { overwrite }));
    if (!overwrite && (!doc.dirty || doc.conflict || doc.locked)) return Promise.resolve();
    doc.saving = this.#write(doc, overwrite)
      .catch((err) => {
        this.#host.message(`${doc.name} isn't saved: ${errorText(err)}`, 'bad');
      })
      .finally(() => {
        doc.saving = null;
        this.#tellUnsaved();
        if (doc.dir === this.#dir) {
          this.#paintStrip();
          if (this.active === doc) {
            this.#paintBanner();
            this.#askBlame();
          }
        }
        // Typed while it was being written.
        if (doc.dirty && !doc.conflict && !doc.closed && !doc.failed) {
          doc.timer = setTimeout(() => this.save(doc), SAVE_DELAY);
        }
      });
    return doc.saving;
  }

  /** Save what is being typed as well. False when something is still not saved. */
  async finish(doc) {
    const taken = await doc.commit();
    await this.save(doc);
    return doc.closed || (taken && !doc.dirty);
  }

  async #write(doc, overwrite) {
    doc.failed = true;
    if (recall('finalNewline', false) && doc.model && doc.mode === 'text') this.#code.endWithNewline(doc);
    for (let tries = 0; tries < 3; tries++) {
      // Without edits it's the bytes that were read, also when their line endings are mixed.
      const text = doc.dirty ? doc.text : doc.base;
      const version = doc.model?.getAlternativeVersionId();
      const stamp = overwrite ? null : doc.stamp;
      const answer = await this.#api.fileSave(doc.dir, doc.path, { text, bom: doc.bom, stamp });
      if (answer.saved) {
        this.#saved(doc, text, version, answer.stamp);
        return;
      }
      if (answer.stamp === null) {
        doc.conflict = { gone: true, text: null, stamp: null };
        doc.failed = false;
        return;
      }
      const now = await this.#api.fileRead(doc.dir, doc.path);
      if (now.text === text && now.bom === doc.bom) {
        // Someone wrote just this: nothing left to save.
        this.#saved(doc, text, version, now.stamp);
        return;
      }
      if (now.text !== doc.base) {
        doc.conflict = { gone: false, text: now.text, stamp: now.stamp, read: now };
        doc.failed = false;
        return;
      }
      doc.stamp = now.stamp; // only its time changed (a checkout, a formatter): once more
    }
    throw new Error('it keeps changing on disk');
  }

  #saved(doc, text, version, stamp) {
    doc.stamp = stamp;
    doc.base = text;
    if (doc.model) doc.savedVersion = version ?? doc.model.getAlternativeVersionId();
    doc.conflict = null;
    doc.gone = false;
    doc.failed = false;
  }

  /** Save everything. Resolves to how many documents still aren't. */
  async flush() {
    const done = await Promise.all([...this.#all()].map((doc) => this.finish(doc)));
    return done.filter((saved) => !saved).length;
  }

  // -------------------------------------------------------------------------
  // What changed on disk

  /** Look at the open files again. Called every few seconds while the view shows. */
  async refresh() {
    const dir = this.#dir;
    const docs = [...(this.#set()?.open ?? [])];
    if (!docs.length) return;
    const known = docs.map((doc) => doc.stamp);
    const stamps = await this.#api.fileStamps(
      dir,
      docs.map((doc) => doc.path),
    );
    await Promise.all(
      docs.map(async (doc, i) => {
        // Saved, or closed, while we were asking. Or a table is writing: it says when it's done.
        if (doc.closed || doc.saving || doc.writing || doc.stamp !== known[i]) return;
        const stamp = stamps[i];
        if (stamp === doc.stamp) return;
        if (stamp === null) {
          if (doc.dirty) await this.save(doc);
          else if (!doc.gone) doc.gone = true;
        } else if (doc.conflict) {
          if (doc.conflict.stamp !== stamp) await this.#lookAgain(doc);
        } else if (doc.dirty) {
          await this.save(doc);
        } else {
          await this.#reread(doc);
        }
      }),
    );
    if (dir !== this.#dir) return;
    this.#paintBanner();
    this.#paintStrip();
    const doc = this.active;
    if (doc?.changes) await this.#paintBody({ again: true });
  }

  async #reread(doc) {
    const read = await this.#api.fileRead(doc.dir, doc.path);
    if (doc.closed || doc.dirty || doc.saving) return;
    const { kind, locked } = doc;
    this.#load(doc, read);
    // Another view, or the editor has to stop taking edits (or may again).
    if (kind !== doc.kind || locked !== doc.locked) this.#paint();
    else this.#updateViewer(doc);
  }

  /**
   * A viewer wrote the file itself: it was at `before` and is at `stamp` now. Take the new text along, for
   * undoing and for showing it as text. The stamp only changes together with the text.
   */
  async #wrote(doc, before, stamp) {
    const { past, base } = doc;
    const ours = doc.stamp === before;
    await this.#reread(doc);
    // Someone else wrote in between, before it or right after: theirs isn't ours to take back.
    if (!ours || doc.stamp !== stamp) return;
    doc.past = past;
    this.#step(doc, base);
  }

  /** The file changed once more while the user was deciding. */
  async #lookAgain(doc) {
    const now = await this.#api.fileRead(doc.dir, doc.path);
    if (!doc.conflict) return;
    Object.assign(doc.conflict, { gone: false, text: now.text, stamp: now.stamp, read: now, kept: false });
    if (doc.conflict.comparing && this.active === doc) await this.#paintBody({ again: true });
  }

  #showConflict() {
    const doc = this.active;
    if (!doc?.conflict) return;
    doc.conflict.kept = false;
    this.#paintBanner();
  }

  /** Ctrl+S: save now, or ask again what to do about a change on disk. */
  saveNow() {
    this.#showConflict();
    return this.active ? this.finish(this.active) : Promise.resolve(true);
  }

  #paintBanner() {
    const doc = this.active;
    this.state.hidden = !doc?.conflict?.kept;
    const banner = doc ? this.#bannerFor(doc) : null;
    const key = banner ? JSON.stringify([doc.path, banner.tone, banner.text, banner.actions.map(([label]) => label)]) : '';
    if (key === this.banner.dataset.key && this.banner.hidden === !banner) return;
    this.banner.dataset.key = key;
    this.banner.hidden = !banner;
    this.banner.className = `doc-banner ${banner?.tone ?? ''}`;
    if (!banner) {
      this.banner.replaceChildren();
      return;
    }
    const actions = el('span', 'doc-banner-actions');
    for (const [label, title, action] of banner.actions) {
      actions.append(
        button('', label, title, () => {
          Promise.resolve(action()).catch((err) => this.#host.message(errorText(err), 'bad'));
        }),
      );
    }
    this.banner.replaceChildren(el('span', 'doc-banner-text', banner.text), actions);
  }

  #bannerFor(doc) {
    const { conflict } = doc;
    const again = async () => {
      await this.save(doc, { overwrite: true });
      this.#paint();
    };
    if (conflict && !conflict.kept) {
      const keep = [
        'Keep my edits',
        "They stay here and aren't saved until you decide",
        () => {
          conflict.kept = true;
          conflict.comparing = false;
          this.#paint();
        },
      ];
      if (conflict.gone) {
        return {
          tone: 'bad',
          text: `${doc.name} was deleted while you were editing it. Your edits aren't saved.`,
          actions: [['Save it again', 'Make the file again, with your edits', again], keep],
        };
      }
      const compare = conflict.comparing ? 'Stop comparing' : 'Compare';
      const actions = [
        [
          'Reload',
          'Take the version on disk and drop your edits',
          () => {
            this.#load(doc, conflict.read);
            this.#paint();
          },
        ],
        keep,
        ['Overwrite', 'Save your edits over the version on disk', again],
      ];
      if (conflict.text !== null) {
        actions.unshift([
          compare,
          'The version on disk next to yours',
          () => {
            conflict.comparing = !conflict.comparing;
            if (conflict.comparing) doc.mode = 'text';
            this.#paint();
          },
        ]);
      }
      return { tone: 'bad', text: `${doc.name} changed on disk while you were editing it. Your edits aren't saved.`, actions };
    }
    if (doc.gone) {
      return {
        tone: 'warn',
        text: `${doc.name} was deleted.`,
        actions: [
          ...(doc.isText && !doc.readOnly ? [['Save it again', 'Make the file again', again]] : []),
          ['Close', 'Close this document', () => this.#discard(doc)],
        ],
      };
    }
    if (doc.mixed && doc.mode === 'text') {
      const model = doc.model;
      const eol = model ? (model.getEOL() === '\r\n' ? 'CRLF' : 'LF') : 'the same';
      return {
        tone: 'warn',
        text: `This file mixes line endings, and saving it makes them all ${eol}.`,
        actions: [
          [
            'Edit anyway',
            'The line endings change with your first edit',
            () => {
              doc.mixed = false;
              doc.eol = eol.toLowerCase();
              this.#paint({ focus: true });
            },
          ],
        ],
      };
    }
    if (doc.readOnly && (doc.mode === 'text' || doc.type?.name === 'markdown')) {
      return { tone: '', text: `Read-only: ${doc.readOnly}.`, actions: [] };
    }
    return null;
  }

  // -------------------------------------------------------------------------
  // Drawing

  #paint({ focus = false } = {}) {
    const doc = this.active;
    this.element.hidden = !doc;
    this.#paintStrip();
    this.#paintBar();
    this.#paintBanner();
    this.#paintBody({ focus }).catch((err) => this.#host.message(errorText(err), 'bad'));
    this.#host.changed();
  }

  #drawStrip() {
    const { open = [], active = null } = this.#set() ?? {};
    const key = JSON.stringify([open.map((doc) => [doc.path, doc.dirty, Boolean(doc.conflict), doc.gone]), active?.path]);
    if (key === this.strip.dataset.key) return;
    this.strip.dataset.key = key;
    const twice = (doc) => open.some((other) => other !== doc && other.name === doc.name);
    this.strip.replaceChildren(
      ...open.map((doc) => {
        const tab = el('div', `doc-tab${doc.gone ? ' gone' : ''}${doc.conflict ? ' conflict' : ''}`);
        tab.dataset.path = doc.path;
        tab.setAttribute('role', 'tab');
        tab.setAttribute('aria-selected', String(doc === active));
        tab.append(el('span', 'doc-name', doc.name));
        if (twice(doc)) tab.append(el('span', 'doc-parent', doc.path.split('/').slice(-2, -1)[0] ?? ''));
        const dot = el('span', 'doc-dot');
        dot.hidden = !doc.dirty;
        const close = el('button', 'icon-button doc-close', '×');
        close.type = 'button';
        close.tabIndex = -1;
        close.title = 'Close (or middle-click)';
        close.setAttribute('aria-label', `Close ${doc.name}`);
        tab.append(dot, close);
        tab.title = doc.dirty ? `${doc.path}\nNot saved yet` : doc.path;
        return tab;
      }),
    );
    this.strip.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }

  #paintBar() {
    const doc = this.active;
    if (!doc) return;
    this.path.textContent = doc.path;
    setTip(this.path, doc.file);
    const both = doc.type && !doc.type.only && doc.isText;
    this.modes.hidden = !both;
    this.pageButton.textContent = doc.type?.label ?? 'Page';
    this.pageButton.setAttribute('aria-pressed', String(doc.mode === 'page'));
    this.textButton.setAttribute('aria-pressed', String(doc.mode === 'text'));
    if (doc.type?.name === 'markdown') {
      setTip(this.pageButton, 'The way it reads (Ctrl+Shift+M)');
      setTip(this.textButton, 'As Markdown text (Ctrl+Shift+M)');
    }
    this.changesButton.hidden = !this.#host.inRepo() || !(doc.isText || doc.type?.compare);
    this.changesButton.setAttribute('aria-pressed', String(doc.changes));
  }

  /** `again`: the same view, but what it compares with may have changed. */
  async #paintBody({ focus = false, again = false } = {}) {
    const mayFocus = askFocus();
    const seq = ++this.#paintSeq;
    const doc = this.active;
    if (!doc) {
      this.#show(null);
      return;
    }
    const goTo = doc.goTo ?? null;
    const comparesPictures = doc.changes && doc.type?.compare && doc.mode === 'page';
    let original = null;
    if (doc.conflict?.comparing) {
      original = doc.conflict.text;
    } else if (doc.changes && !comparesPictures && doc.isText) {
      const committed = await this.#api.fileCommitted(doc.dir, doc.path);
      if (seq !== this.#paintSeq) return;
      if (committed && committed.text === null) {
        doc.changes = false;
        this.#paintBar();
        this.#host.message(`${doc.name} wasn't text in the last commit.`, 'warn');
      } else {
        original = committed?.text ?? '';
      }
    }
    if (original !== null || (doc.mode === 'text' && doc.isText)) {
      this.#show(this.#code.element);
      if (!(await this.#code.show(doc, { original, goTo }))) return;
      doc.goTo = null;
      if (doc.mixed) this.#paintBanner(); // now it's known what they'd become
      if (focus && !again && mayFocus()) this.#code.focus();
      return;
    }
    if (doc.mode === 'page' && doc.type && (doc.isText || doc.type.reads)) {
      // Mixed line endings, looked at as text: a page works on the file's own text, not the editor's.
      if (doc.mixed && doc.model && !doc.dirty) {
        this.#code.drop(doc);
        doc.content = doc.base;
      }
      const viewer = this.#viewer(doc, comparesPictures ? 'compare' : 'page');
      // A table reads the file itself: it has to have the edits.
      if (doc.type.name === 'table' && doc.dirty) await this.save(doc);
      if (seq !== this.#paintSeq) return;
      this.#show(viewer.element, viewer.tools);
      if (viewer.seen !== doc.version) this.#updateViewer(doc);
      if (focus && !again && mayFocus()) viewer.focus();
      if (doc.anchor) viewer.goTo?.(doc.anchor);
      doc.anchor = '';
      return;
    }
    this.note.replaceChildren(
      el('p', null, doc.kind === 'large' ? `This file is too big to show here (${sizeText(doc.size)}).` : `This isn't text (${sizeText(doc.size)}).`),
      button('', 'Show in File Explorer', null, () => this.#reveal(doc)),
    );
    this.#show(this.note);
  }

  #show(element, tools = []) {
    // Hidden, not taken out: a frame would load again and a video would stop.
    for (const child of this.body.children) child.hidden = child !== element;
    if (tools.length !== this.tools.childElementCount || tools.some((tool, i) => this.tools.children[i] !== tool)) {
      this.tools.replaceChildren(...tools);
    }
    this.foot.hidden = element !== this.#code.element;
  }

  #viewer(doc, which) {
    let viewer = doc.viewers.get(which);
    if (!viewer) {
      const create = which === 'compare' ? createImageCompare : doc.type.create;
      viewer = create({ doc, api: this.#api, host: this.#viewerHost });
      viewer.seen = doc.version;
      doc.viewers.set(which, viewer);
      this.body.append(viewer.element);
    }
    return viewer;
  }

  #updateViewer(doc) {
    for (const viewer of doc.viewers.values()) {
      if (viewer.seen === doc.version) continue;
      viewer.seen = doc.version;
      viewer.update();
    }
  }

  #viewerHost = {
    message: (text, tone) => this.#host.message(text, tone),
    open: (path, options) => this.open(path, options),
    edit: (doc, text) => this.#edit(doc, text),
    typing: () => this.#tellUnsaved(),
    saved: (doc, before, stamp) =>
      this.#wrote(doc, before, stamp).catch((err) => this.#host.message(errorText(err), 'bad')),
    copy: (text, what) => this.#host.copy(text, what),
    colorize,
    recall,
    remember,
  };

  // -------------------------------------------------------------------------
  // Views, menus

  async #setMode(mode) {
    const doc = this.active;
    if (!doc || doc.mode === mode) return;
    const mayFocus = askFocus();
    if (!(await doc.commit()) || doc.closed || this.active !== doc) return;
    doc.mode = mode;
    doc.wasPage = false; // chosen by hand now
    if (doc.conflict) doc.conflict.comparing = false;
    if (doc.type?.name === 'markdown') remember('markdown', mode);
    if (mode === 'page') doc.changes &&= Boolean(doc.type.compare);
    this.#paint({ focus: mayFocus() });
  }

  /** Ctrl+Shift+M: a page as text, and back. */
  switchMode() {
    if (!this.modes.hidden && this.active) this.#setMode(this.active.mode === 'page' ? 'text' : 'page');
  }

  async #toggleChanges() {
    const doc = this.active;
    const mayFocus = askFocus();
    if (!(await doc.commit()) || doc.closed || this.active !== doc) return;
    doc.changes = !doc.changes;
    // Text is compared as text; going back shows the page again.
    if (doc.changes && !doc.type?.compare && doc.mode === 'page') {
      doc.mode = 'text';
      doc.wasPage = true;
    } else if (!doc.changes && doc.wasPage) {
      doc.mode = 'page';
      doc.wasPage = false;
    }
    this.#paint({ focus: mayFocus() });
  }

  toggleWordWrap() {
    const wordWrap = !recall('wordWrap', true);
    remember('wordWrap', wordWrap);
    this.#code.setOptions({ wordWrap });
  }

  #reveal(doc) {
    this.#api.fileReveal(doc.dir, doc.path).catch((err) => this.#host.message(errorText(err), 'bad'));
  }

  async #moreMenu() {
    const doc = this.active;
    const check = (on, label) => `${on ? '✓ ' : ''}${label}`;
    const picked = await showMenu({
      anchor: this.more,
      title: doc.name,
      items: [
        { label: check(recall('wordWrap', true), 'Word wrap'), detail: 'Alt+Z', value: 'wrap' },
        { label: check(recall('minimap', false), 'Minimap'), value: 'minimap' },
        { label: check(recall('finalNewline', false), 'Add a final newline when saving'), value: 'newline' },
        { label: 'Comment on the selected lines…', value: 'comment', disabled: this.foot.hidden, separatorBefore: true },
        { label: 'Copy path', value: 'path', separatorBefore: true },
        { label: 'Copy relative path', value: 'relative' },
        { label: 'Show in File Explorer', value: 'reveal' },
        { label: 'Close the other documents', value: 'others', disabled: this.#set().open.length < 2, separatorBefore: true },
      ],
    });
    if (picked === 'wrap') this.toggleWordWrap();
    else if (picked === 'minimap') {
      const minimap = !recall('minimap', false);
      remember('minimap', minimap);
      this.#code.setOptions({ minimap });
    } else if (picked === 'newline') remember('finalNewline', !recall('finalNewline', false));
    else if (picked === 'comment') this.#openComment(doc);
    else if (picked === 'path') this.#host.copy(doc.file, 'the path');
    else if (picked === 'relative') this.#host.copy(doc.path, 'the relative path');
    else if (picked === 'reveal') this.#reveal(doc);
    else if (picked === 'others') for (const other of [...this.#set().open]) if (other !== doc) await this.close(other);
  }

  /** Right-click in the text. */
  async #textMenu(doc, at) {
    const picked = await showMenu({
      anchor: at,
      items: [
        { label: 'Comment on these lines…', value: 'comment' },
        { label: 'Cut', detail: 'Ctrl+X', value: 'editor.action.clipboardCutAction', disabled: Boolean(doc.locked), separatorBefore: true },
        { label: 'Copy', detail: 'Ctrl+C', value: 'editor.action.clipboardCopyAction' },
        { label: 'Find', detail: 'Ctrl+F', value: 'actions.find', separatorBefore: true },
        { label: 'Go to line…', detail: 'Ctrl+G', value: 'editor.action.gotoLine' },
        { label: 'All commands', detail: 'F1', value: 'editor.action.quickCommand' },
      ],
    });
    if (picked === 'comment') this.#openComment(doc);
    else if (picked) this.#code.run(picked);
  }

  // -------------------------------------------------------------------------
  // The line under the text, and comments on lines

  #moved(doc, cursor) {
    const line = doc.cursor.line !== cursor.line;
    doc.cursor = cursor;
    const eol = doc.model?.getEOL() === '\r\n' ? 'CRLF' : 'LF';
    this.where.textContent = `Ln ${cursor.line}, Col ${cursor.column} · ${eol}${doc.bom ? ' · BOM' : ''}`;
    if (line || !this.blame.dataset.id) this.#askBlame();
  }

  #askBlame() {
    clearTimeout(this.#blameTimer);
    this.#blameTimer = setTimeout(() => {
      this.#showBlame().catch((err) => console.warn('blame', err));
    }, BLAME_DELAY);
  }

  async #showBlame() {
    const doc = this.active;
    if (!doc || this.foot.hidden) return;
    // Lines move while there are edits git can't see yet.
    if (!this.#host.inRepo() || doc.dirty) {
      this.#paintBlame(null, '');
      return;
    }
    const { line } = doc.cursor;
    const key = `${doc.file}|${doc.stamp}|${line}`;
    if (!this.#blames.has(key)) {
      const answer = await this.#api.fileBlame(doc.dir, doc.path, line);
      if (this.#blames.size > 500) this.#blames.clear();
      this.#blames.set(key, answer);
      if (this.active !== doc || doc.cursor.line !== line) return;
    }
    this.#paintBlame(this.#blames.get(key), 'Not committed yet');
    if (!this.#blames.get(key)) this.#blames.delete(key); // it will be, some day
  }

  #paintBlame(blame, none) {
    this.blame.disabled = !blame;
    this.blame.dataset.id = blame?.id ?? '';
    this.blame.textContent = blame ? `${blame.author}, ${age(blame.time)} · ${blame.subject}` : none;
  }

  #openComment(doc) {
    const lines = this.#code.selectedLines();
    if (!lines.length) return;
    const [first, last] = [lines[0].number, lines.at(-1).number];
    const place = first === last ? `line ${first}` : `lines ${first}-${last}`;
    const area = el('textarea', 'text-input');
    area.rows = 3;
    area.placeholder = `Comment on ${place}`;
    area.setAttribute('aria-label', area.placeholder);
    const save = () => {
      const body = area.value.trim();
      if (!body) {
        area.focus();
        return;
      }
      if (this.#host.comment(doc, lines, body)) this.#closeComment();
    };
    area.addEventListener('keydown', (event) => {
      if (event.isComposing) return;
      if (event.key === 'Escape') this.#closeComment();
      else if (event.key === 'Enter' && event.ctrlKey) save();
      else return;
      event.preventDefault();
      event.stopPropagation();
    });
    const actions = el('div', 'comment-actions');
    actions.append(
      button('', 'Cancel', 'Esc', () => this.#closeComment()),
      button('primary', 'Add comment', 'Ctrl+Enter', save),
    );
    this.writing.replaceChildren(el('div', 'comment-place', place), area, actions);
    this.writing.hidden = false;
    area.focus();
  }

  #closeComment() {
    const had = this.writing.contains(document.activeElement);
    this.writing.hidden = true;
    this.writing.replaceChildren();
    if (had) this.#code.focus();
  }

  focus() {
    const doc = this.active;
    if (!doc) return;
    if (!this.#code.element.hidden) this.#code.focus();
    else doc.viewers.get(doc.changes ? 'compare' : 'page')?.focus();
  }

  /** For diagnostics and tests. */
  describe() {
    return (this.#set()?.open ?? []).map((doc) => ({
      path: doc.path,
      active: doc === this.active,
      mode: doc.mode,
      kind: doc.kind,
      dirty: doc.dirty,
      conflict: Boolean(doc.conflict),
      cursor: doc.cursor,
      text: doc.isText ? doc.text : null,
    }));
  }
}
