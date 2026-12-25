// A Markdown file as a page, edited one block at a time as Markdown (specs/files/spec.md, B29 to
// B35, and specs/decisions/markdown-blocks.md). notebook.js uses the same renderer for its cells.
//
// The text is untrusted. markdown-it only parses it, and the page is built from its tokens with
// createElement and textContent. HTML in the text goes through a small tag reader with an allow
// list. Links have no `href`, so nothing in here can navigate, and ids from the text are never real
// ids: a heading called "Sidebar" would take over the window's own #sidebar.

import { diagramNode } from './diagram.js';
import { showMenu } from './dialogs.js';
import { icon } from './icons.js';
import { resolvePath } from './links.js';
import { button, el } from './reviewparts.js';
import { setTip } from './tooltip.js';

// ------------------------------------------------------------------------------------ the parser

let markdown = null;

function parser() {
  if (!markdown) {
    markdown = window.markdownit({ html: true, linkify: true });
    // Only addresses with a scheme: guessing would turn CLAUDE.md and main.rs into web links.
    markdown.linkify.set({ fuzzyLink: false, fuzzyEmail: false });
  }
  return markdown;
}

/** A text by lines, counted like markdown-it does. Offsets are into the text as it is in the file. */
class Lines {
  constructor(text) {
    this.text = text;
    this.starts = [0];
    this.ends = []; // without the line ending
    for (const match of text.matchAll(/\r\n?|\n/g)) {
      this.ends.push(match.index);
      this.starts.push(match.index + match[0].length);
    }
    this.ends.push(text.length);
  }

  get count() {
    return this.ends.length;
  }

  /** Lines from..to (not included), with \n between them. */
  plain(from, to) {
    return this.text.slice(this.starts[from], this.ends[to - 1]).replace(/\r\n?/g, '\n');
  }

  /** The line after the last one with text. */
  get end() {
    let line = this.count;
    while (line && this.blank(line - 1)) line -= 1;
    return line;
  }

  /** Outside the file counts as blank too. */
  blank(line) {
    return line < 0 || line >= this.count || !this.text.slice(this.starts[line], this.ends[line]).trim();
  }

  /** The line ending around `line`. A file without any gets the system's. */
  eol(line = 0) {
    const at = (n) => this.text.slice(this.ends[n], this.starts[n + 1] ?? this.text.length);
    return at(line) || (line > 0 && at(line - 1)) || at(0) || (navigator.userAgent.includes('Windows') ? '\r\n' : '\n');
  }

  /** The text with lines from..to being `value`. Lines that stay the same keep their own line endings. */
  replace(from, to, value) {
    const old = this.plain(from, to).split('\n');
    const now = value.split('\n');
    const most = Math.min(old.length, now.length);
    let head = 0;
    while (head < most && old[head] === now[head]) head += 1;
    let tail = 0;
    while (tail < most - head && old.at(-1 - tail) === now.at(-1 - tail)) tail += 1;
    const eol = this.eol(from);
    const middle = now.slice(head, now.length - tail);
    const first = from + head;
    const last = to - tail;
    if (first < last && middle.length) return this.#splice(this.starts[first], this.ends[last - 1], middle.join(eol));
    // Whole lines come or go, with the line ending after them, or before them at the end.
    if (tail) return this.#splice(this.starts[first], this.starts[last], middle.map((line) => line + eol).join(''));
    return this.#splice(this.ends[first - 1], this.ends[last - 1], middle.map((line) => eol + line).join(''));
  }

  /** The text without the block on lines from..to, and without the gap it leaves. */
  remove(from, to) {
    let rest = to;
    while (rest < this.count && this.blank(rest)) rest += 1;
    if (rest < this.count) {
      const gap = this.blank(from - 1) && this.blank(to) ? 1 : 0;
      return this.#splice(this.starts[from], this.starts[to + gap], '');
    }
    let before = from;
    while (before > 0 && this.blank(before - 1)) before -= 1;
    if (!before) return this.text.slice(this.starts[to] ?? this.text.length);
    return this.#splice(this.ends[before - 1], this.ends[to - 1], '');
  }

  /** The text with `value` as a block of its own after line `to` - 1. */
  insertAfter(to, value) {
    const eol = this.eol(Math.max(0, to - 1));
    const block = value.replace(/\n/g, eol);
    if (!to) return block + this.text;
    const at = this.ends[to - 1];
    return this.#splice(at, at, eol + eol + block + (this.blank(to) ? '' : eol));
  }

  #splice(from, to, value) {
    return this.text.slice(0, from) + value + this.text.slice(to);
  }
}

/** How many lines the front matter at the start takes; 0 without one. */
function frontMatter(lines) {
  const line = (n) => lines.plain(n, n + 1).trimEnd();
  const fence = line(0);
  if (fence !== '---' && fence !== '+++') return 0;
  for (let n = 1; n < lines.count; n += 1) {
    const text = line(n);
    if (text === fence || (fence === '---' && text === '...')) {
      // Two rulers with text between them aren't front matter: that starts with a key.
      const first = lines.plain(1, n + 1).split('\n').find((l) => l.trim() && !l.trim().startsWith('#')) ?? '';
      return /^\s*(?:["']?[\w.$-][^:=]*[:=]|\[|- )/.test(first) ? n + 1 : 0;
    }
  }
  return 0;
}

/** The top-level blocks of parsed Markdown: { tokens, from, to }, lines counted from `base`. */
function topBlocks(tokens, base, lines) {
  const blocks = [];
  let depth = 0;
  let start = 0;
  tokens.forEach((token, i) => {
    if (!depth) start = i;
    depth += token.nesting;
    if (depth) return;
    const [from, end] = tokens[start].map.map((line) => line + base);
    let to = Math.min(end, lines.count);
    while (to > from + 1 && lines.blank(to - 1)) to -= 1; // a list's lines include the blank ones after it
    blocks.push({ tokens: tokens.slice(start, i + 1), from, to });
  });
  return blocks;
}

/**
 * `<details>` in one HTML block and `</details>` in a later one: mark the tag as `carried`, so the
 * renderer leaves the element open. Returns how far each block reaches. A tag that's never closed
 * ends with its own block, not with the file.
 */
function carryTags(blocks) {
  const open = [];
  const reach = blocks.map((_, i) => i);
  blocks.forEach((block, i) => {
    const [token] = block.tokens;
    if (token.type !== 'html_block') return;
    token.events = readHtml(token.content);
    const cut = (index) => {
      if (index < 0) return;
      const { event, from } = open[index];
      if (from !== i) {
        event.carried = true;
        reach[from] = i;
      }
      open.length = index;
    };
    for (const event of token.events) {
      if (event.type === 'open') {
        cut(impliedEnd(open, event.tag));
        open.push({ tag: event.tag, event, from: i });
      } else if (event.type === 'close') {
        cut(open.findLastIndex((entry) => entry.tag === event.tag));
      }
    }
  });
  return reach;
}

/**
 * A file's units: a block, or several that an HTML element holds together. A unit whose source
 * didn't change keeps its place on the page when the file does.
 */
function readPage(lines) {
  const units = [];
  const front = frontMatter(lines);
  if (front) units.push({ key: `\0\n${lines.plain(0, front)}`, start: 0, front: true, blocks: [{ from: 0, to: front }] });
  const env = {};
  const blocks = topBlocks(parser().parse(lines.text.slice(lines.starts[front] ?? lines.text.length), env), front, lines);
  const reach = carryTags(blocks);
  for (let i = 0; i < blocks.length; ) {
    let last = reach[i];
    for (let j = i; j <= last; j += 1) last = Math.max(last, reach[j]);
    const start = blocks[i].from;
    units.push({
      key: lines.plain(start, blocks[last].to),
      start,
      base: front,
      blocks: blocks.slice(i, last + 1).map(({ tokens, from, to }) => ({ tokens, from: from - start, to: to - start })),
    });
    i = last + 1;
  }
  return { units, references: JSON.stringify(env.references ?? {}) };
}

// ------------------------------------------------------------------------------ HTML in Markdown

const ALLOWED = new Set(
  ('a abbr b blockquote br caption center cite code dd del details dfn div dl dt em figcaption figure h1 h2 h3 h4 h5 h6 ' +
    'hr i img ins kbd li mark ol p picture pre q rp rt ruby s samp small span strike strong sub summary sup table tbody ' +
    'td tfoot th thead tr tt u ul var wbr').split(' '),
);
const VOID = new Set(['br', 'hr', 'img', 'wbr']);
/** Their content isn't text for a reader, so it goes too. Other unknown tags leave theirs. */
const DROPPED = new Set(['script', 'style', 'iframe', 'object', 'template', 'noscript', 'noembed', 'noframes', 'title']);
/** Tags that end an open one before them: </li>, </td> and </p> are optional. */
const ENDS = {
  li: ['li'],
  p: ['p'],
  dt: ['dt', 'dd'],
  dd: ['dt', 'dd'],
  td: ['td', 'th'],
  th: ['td', 'th'],
  tr: ['td', 'th', 'tr'],
  thead: ['td', 'th', 'tr', 'thead', 'tbody', 'tfoot'],
  tbody: ['td', 'th', 'tr', 'thead', 'tbody', 'tfoot'],
  tfoot: ['td', 'th', 'tr', 'thead', 'tbody', 'tfoot'],
};
const SCOPE = new Set(['table', 'ul', 'ol', 'dl', 'details', 'summary', 'div', 'blockquote', 'li', 'td', 'th', 'dd']);

/** Where to cut the stack of open elements before opening `tag`, or -1. */
function impliedEnd(stack, tag) {
  const ends = ENDS[tag];
  let cut = -1;
  for (let i = stack.length - 1; ends && i >= 0; i -= 1) {
    if (stack[i].kind === 'markdown') break;
    if (ends.includes(stack[i].tag)) cut = i;
    else if (SCOPE.has(stack[i].tag)) break;
  }
  return cut;
}

/** `&amp;` and the like. The parser's own decoder also takes backslash escapes, so those are escaped. */
const decodeEntities = (text) =>
  text.includes('&') ? parser().utils.unescapeAll(text.replace(/\\/g, '\\\\')) : text;

/** Reads the tag at `at`: { name, closing, empty, attrs, end }, or null when it isn't one. Without a `>`, end is 0. */
function readTag(text, at) {
  const start = /<(\/?)([a-z][a-z0-9-]*)(?=[\s/>])/iy;
  start.lastIndex = at;
  const match = start.exec(text);
  if (!match) return null;
  const attrs = new Map();
  const attribute = /[\s/]*([^\s"'<>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/y;
  let end = start.lastIndex;
  while (end < text.length) {
    attribute.lastIndex = end;
    const attr = attribute.exec(text);
    if (attr) {
      const name = attr[1].toLowerCase();
      if (!attrs.has(name)) attrs.set(name, decodeEntities(attr[2] ?? attr[3] ?? attr[4] ?? ''));
      end = attribute.lastIndex;
    } else if (text[end] === '>') {
      return { name: match[2].toLowerCase(), closing: Boolean(match[1]), empty: text[end - 1] === '/', attrs, end: end + 1 };
    } else {
      end += 1;
    }
  }
  return { end: 0 };
}

/**
 * HTML as a list of { type: 'text', text } | { type: 'void' | 'open', tag, attrs } |
 * { type: 'close', tag }. Only allowed tags are in it, and no comments. An `open` with `skip` is a
 * dropped element that isn't closed in this text.
 */
function readHtml(text) {
  const events = [];
  let shown = 0; // everything before is in `events`
  let at = 0;
  let unfinished = 0;
  const upTo = (end) => {
    if (end > shown) events.push({ type: 'text', text: decodeEntities(text.slice(shown, end)) });
  };
  const after = (mark, from) => {
    const found = text.indexOf(mark, from);
    return found < 0 ? text.length : found + mark.length;
  };
  while ((at = text.indexOf('<', at)) >= 0) {
    let end;
    if (text.startsWith('<!--', at)) end = after('-->', at + 4);
    else if (text.startsWith('<![CDATA[', at)) end = after(']]>', at);
    else if (text[at + 1] === '!' || text[at + 1] === '?') end = after('>', at);
    if (end) {
      upTo(at);
      at = shown = end;
      continue;
    }
    const tag = readTag(text, at);
    if (!tag?.end) {
      // Every tag that never ends is read to the end of the text: a thousand of them would take minutes.
      if (tag && (unfinished += 1) > 20) break;
      at += 1;
      continue;
    }
    upTo(at);
    at = shown = tag.end;
    const { name } = tag;
    if (DROPPED.has(name)) {
      if (tag.closing) events.push({ type: 'close', tag: name });
      else if (!tag.empty) {
        const close = new RegExp(`</${name}(?=[\\s/>])`, 'gi');
        close.lastIndex = at;
        const found = close.exec(text);
        if (!found) {
          events.push({ type: 'open', tag: name, attrs: tag.attrs, skip: true });
          return events;
        }
        at = shown = after('>', found.index);
      }
    } else if (!ALLOWED.has(name)) {
      continue;
    } else if (tag.closing) {
      events.push({ type: 'close', tag: name });
    } else if (VOID.has(name)) {
      events.push({ type: 'void', tag: name, attrs: tag.attrs });
    } else {
      events.push({ type: 'open', tag: name, attrs: tag.attrs });
      if (tag.empty) events.push({ type: 'close', tag: name });
    }
  }
  upTo(text.length);
  return events;
}

// ---------------------------------------------------------------------------- links and pictures

function decodeUrl(text) {
  try {
    return decodeURIComponent(text);
  } catch {
    return text; // a lone % is just that
  }
}

/** Where a link leads: { web } | { anchor } | { path, line }, or null when it's not one to follow. */
function linkTarget(href) {
  // Control characters are how `java\nscript:` gets past a check.
  const url = String(href ?? '').replace(/[\u0000-\u001f]/g, '').trim();
  if (!url) return null;
  if (url.startsWith('#')) return { anchor: decodeUrl(url.slice(1)) };
  if (url.startsWith('//')) return { web: `https:${url}` };
  const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(url)?.[1].toLowerCase();
  if (scheme) return ['http', 'https', 'mailto'].includes(scheme) ? { web: url } : null;
  const [, path, hash = ''] = /^([^?#]*)(?:\?[^#]*)?(?:#(.*))?$/.exec(url);
  return { path: decodeUrl(path).replace(/\\/g, '/'), line: Number(/^L(\d+)/.exec(hash)?.[1]) || null, anchor: decodeUrl(hash) };
}

const slug = (text) =>
  text.trim().toLowerCase().replace(/[^\p{L}\p{M}\p{N}\p{Pc}\- ]/gu, '').replace(/ /g, '-');

/** The heading (or `<a name>`) a `#link` means, with GitHub's names: the second "Usage" is usage-1. */
function findAnchor(root, name) {
  const wanted = name.replace(/^user-content-/, '');
  const taken = new Map();
  for (const node of root.querySelectorAll('h1, h2, h3, h4, h5, h6, [data-name]')) {
    if (node.dataset.name === wanted) return node;
    if (!/^H\d$/.test(node.tagName)) continue;
    const base = slug(node.textContent);
    let id = base;
    while (taken.has(id)) {
      taken.set(base, taken.get(base) + 1);
      id = `${base}-${taken.get(base)}`;
    }
    taken.set(id, 0);
    if (id === wanted || id === wanted.toLowerCase()) return node;
  }
  return null;
}

/** Scroll `node` to the top, and open every closed `<details>` it's in. */
function scrollTo(scroller, node) {
  openAround(node);
  stayAt(scroller, () => {
    scroller.scrollTop += node.getBoundingClientRect().top - scroller.getBoundingClientRect().top - 12;
  });
}

/** Go where a `#link` leads. */
function goToAnchor(anchor, { root, scroller, host }) {
  const node = anchor && findAnchor(root, anchor);
  if (node) scrollTo(scroller, node);
  else if (!anchor || anchor === 'top') scroller.scrollTop = 0;
  else host.message(`There's no heading for #${anchor} in this file.`, 'warn');
}

function openAround(node) {
  for (let up = node.closest('details'); up; up = up.parentElement?.closest('details')) up.open = true;
}

/**
 * Scroll with `align`, and again while the pictures and diagrams there are filled in: they'd push the
 * place away. Until the user does something, or it's been a while.
 */
function stayAt(scroller, align) {
  stopStaying();
  align();
  const observer = new ResizeObserver(align);
  observer.observe(scroller.firstElementChild);
  const done = new AbortController();
  stopStaying = () => {
    observer.disconnect();
    done.abort();
  };
  for (const type of ['wheel', 'pointerdown', 'keydown']) scroller.addEventListener(type, stopStaying, { passive: true, signal: done.signal });
  setTimeout(stopStaying, 3000);
}

let stopStaying = () => {}; // only the last place counts

/** Links in `root`: files open as documents, headings scroll, web addresses are copied. */
function wireLinks(root, { doc, host, scroller = () => root.closest('[data-scrolls]'), headings = () => root }) {
  const linkAt = (event) => {
    const node = event.target instanceof Element ? event.target : event.target?.parentElement;
    return node?.closest('a[data-href]') ?? node?.closest('[data-href]') ?? null;
  };
  const goTo = (anchor) => goToAnchor(anchor, { root: headings(), scroller: scroller(), host });
  const follow = (event) => {
    const link = linkAt(event);
    if (!link) return;
    event.preventDefault();
    if (event.type === 'auxclick') return;
    // The end of selecting the link's text isn't a click on it.
    if (event.type === 'click' && event.detail && String(getSelection()).trim()) return;
    const target = linkTarget(link.dataset.href);
    if (!target) return;
    if (target.web) return void host.copy(target.web, 'the link');
    if (target.path === undefined) return goTo(target.anchor);
    const path = resolvePath(doc.path, target.path);
    if (path === null) host.message("That link leads out of this directory, so it isn't opened.", 'warn');
    else if (path === doc.path || !target.path) goTo(target.anchor);
    else if (path) host.open(path, target.line ? { line: target.line } : { anchor: target.anchor });
  };
  root.addEventListener('click', follow);
  root.addEventListener('auxclick', follow);
  root.addEventListener('mousedown', (event) => {
    if (event.button === 1 && linkAt(event)) event.preventDefault(); // no autoscroll from a link
  });
  root.addEventListener('dragstart', (event) => {
    if (linkAt(event) || event.target.tagName === 'IMG') event.preventDefault();
  });
  root.addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && event.target.dataset?.href) follow(event);
  });
}

const DATA_IMAGE = /^data:image\/(?:png|jpe?g|gif|webp|bmp|avif|x-icon|svg\+xml)[;,]/i;

// ---------------------------------------------------------------------------------- the renderer

const CALLOUTS = { note: 'Note', tip: 'Tip', important: 'Important', warning: 'Warning', caution: 'Caution' };
const CALLOUT = new RegExp(`^\\[!(${Object.keys(CALLOUTS).join('|')})\\][ \\t]*(?:\\n|$)`, 'i');
const SPACELESS = new Set(['TABLE', 'THEAD', 'TBODY', 'TFOOT', 'TR', 'UL', 'OL', 'DL', 'PICTURE']);

/**
 * Builds DOM from tokens. Open elements are on one stack, whether Markdown or HTML opened them: an
 * HTML end tag can't close a Markdown element, and the end of a Markdown one closes the HTML in it.
 */
class Renderer {
  #at;
  #stack = []; // { kind: 'block' | 'markdown' | 'html', tag, carried, skip, parent }
  #skipping = 0; // inside a dropped element: nothing is made, so nothing loads either

  constructor(into, context) {
    this.#at = into;
    this.context = context;
  }

  /** One top-level block, in an element of its own: that's what gets edited. Null if nothing shows. */
  block(tokens) {
    const node = el('div', 'md-block');
    this.#open('block', node);
    this.#tokens(tokens);
    // An HTML element that goes on in later blocks stays open, and with it the block it's in.
    for (let top = this.#stack.at(-1); top && (top.kind === 'block' || !top.carried); top = this.#stack.at(-1)) {
      this.#closeTo(this.#stack.length - 1);
    }
    if (node.hasChildNodes()) return node;
    node.remove();
    return null;
  }

  #open(kind, node, { inner = node, tag = '', carried = false, skip = false } = {}) {
    this.#stack.push({ kind, tag, carried, skip, parent: this.#at });
    if (skip) this.#skipping += 1;
    if (!node || this.#skipping) return;
    this.#at.append(node);
    this.#at = inner;
  }

  #closeTo(index) {
    this.#skipping -= this.#stack.slice(index).filter((entry) => entry.skip).length;
    this.#at = this.#stack[index].parent;
    this.#stack.length = index;
  }

  #add(node) {
    if (!this.#skipping) this.#at.append(node);
  }

  #tokens(tokens) {
    tokens.forEach((token, i) => {
      if (token.type === 'inline') this.#inline(token, tokens, i);
      else if (token.type === 'fence' || token.type === 'code_block') this.#code(token);
      else if (token.type === 'hr') this.#add(el('hr'));
      else if (token.type === 'html_block') {
        this.#html(token.events ?? readHtml(token.content));
        const top = this.#stack.at(-1);
        if (top?.skip && !top.carried) this.#closeTo(this.#stack.length - 1);
      } else if (token.nesting > 0) this.#element(token, tokens, i);
      else if (token.nesting < 0) this.#closeTo(this.#stack.findLastIndex((entry) => entry.kind === 'markdown'));
    });
  }

  #element(token, tokens = [], i = 0) {
    if (token.hidden) return this.#open('markdown', null); // the paragraphs of a tight list
    if (token.type === 'table_open') {
      const box = el('div', 'md-table');
      const table = el('table');
      box.append(table);
      return this.#open('markdown', box, { inner: table });
    }
    const quoted = token.type === 'blockquote_open' && tokens[i + 1]?.type === 'paragraph_open' ? tokens[i + 2] : null;
    const kind = quoted && CALLOUT.exec(quoted.content)?.[1].toLowerCase();
    if (kind) {
      const node = el('div', `md-callout ${kind}`);
      node.setAttribute('role', 'note');
      node.append(el('div', 'md-callout-title', CALLOUTS[kind]));
      const firstLine = quoted.children.findIndex((child) => child.type === 'softbreak' || child.type === 'hardbreak');
      quoted.children = firstLine < 0 ? [] : quoted.children.slice(firstLine + 1);
      return this.#open('markdown', node);
    }
    const node = document.createElement(token.tag);
    if (token.type === 'link_open') asLink(node, token.attrGet('href'), token.attrGet('title'));
    if (token.type === 'ordered_list_open' && token.attrGet('start')) node.start = token.attrGet('start');
    const align = /^text-align:(\w+)$/.exec(token.attrGet('style') ?? '');
    if (align) node.style.textAlign = align[1];
    return this.#open('markdown', node);
  }

  #inline(token, tokens, i) {
    const children = token.children ?? [];
    if (tokens[i - 1]?.type === 'paragraph_open' && tokens[i - 2]?.type === 'list_item_open') this.#task(token, children[0]);
    // <script> in a sentence: its text is dropped up to the end tag, if there is one.
    const lastEnd = new Map();
    children.forEach((child, at) => {
      const tag = child.type === 'html_inline' && /^<\/([a-z]+)/i.exec(child.content)?.[1].toLowerCase();
      if (tag && DROPPED.has(tag)) lastEnd.set(tag, at);
    });
    children.forEach((child, at) => {
      if (child.type === 'text' || child.type === 'text_special') this.#text(child.content);
      else if (child.type === 'softbreak') this.#text('\n');
      else if (child.type === 'hardbreak') this.#add(el('br'));
      else if (child.type === 'code_inline') this.#add(el('code', '', child.content));
      else if (child.type === 'image') this.#image(child.attrGet('src'), altText(child.children), new Map([['title', child.attrGet('title')]]));
      else if (child.type === 'html_inline') {
        this.#html(readHtml(child.content).filter((event) => !event.skip || lastEnd.get(event.tag) > at));
      } else if (child.nesting > 0) this.#element(child);
      else if (child.nesting < 0) this.#closeTo(this.#stack.findLastIndex((entry) => entry.kind === 'markdown'));
    });
  }

  /** `- [ ] text`: a checkbox. */
  #task(token, first) {
    const mark = first?.type === 'text' && /^\[([ xX])\](?=\s|$)\s?/.exec(first.content);
    if (!mark || this.#skipping) return;
    first.content = first.content.slice(mark[0].length);
    const box = el('input', 'md-check');
    box.type = 'checkbox';
    box.checked = mark[1] !== ' ';
    this.#at.append(box);
    box.closest('li')?.classList.add('md-task');
    if (this.context.onTask) this.context.onTask(box, token.map[0]);
    else box.disabled = true;
  }

  #text(text) {
    if (this.#skipping || !text) return;
    // Line breaks between HTML tags aren't content.
    if (!text.trim() && (SPACELESS.has(this.#at.tagName) || (this.#at.classList?.contains('md-block') && !this.#at.hasChildNodes()))) return;
    this.#at.append(text);
  }

  #code(token) {
    if (this.#skipping) return;
    const { near = (_, show) => show(), host, changed } = this.context;
    const source = token.content.replace(/\n$/, '');
    // ```js, ```{.js}, ```{python} and ```js {1,3} all name their language first.
    const language = /[\w+#-][\w+#.-]*/.exec(token.info)?.[0].toLowerCase() ?? '';
    if (language === 'mermaid') {
      const slot = el('div', 'md-diagram');
      slot.append(el('div', 'md-diagram-wait', 'Drawing the diagram…'));
      this.#at.append(slot);
      near(slot, async () => {
        slot.replaceChildren(await diagramNode(source));
        changed?.();
      });
      return;
    }
    const pre = el('pre', 'md-code');
    const code = el('code', '', source);
    pre.append(code);
    this.#at.append(pre);
    if (language) near(pre, () => Promise.resolve(host.colorize(code, language)).then(() => changed?.()));
  }

  #html(events) {
    for (const event of events) {
      if (event.type === 'text') {
        this.#text(event.text);
      } else if (event.type === 'close') {
        for (let i = this.#stack.length - 1; i >= 0 && this.#stack[i].kind !== 'markdown'; i -= 1) {
          if (this.#stack[i].tag === event.tag) {
            this.#closeTo(i);
            break;
          }
        }
      } else if (event.skip) {
        this.#open('html', null, event);
      } else {
        const cut = impliedEnd(this.#stack, event.tag);
        if (cut >= 0) this.#closeTo(cut);
        if (event.tag === 'img') this.#image(event.attrs.get('src'), event.attrs.get('alt') ?? '', event.attrs);
        else if (event.type === 'void') this.#add(el(event.tag));
        else this.#open('html', htmlElement(event), { tag: event.tag, carried: event.carried });
      }
    }
  }

  #image(src, alt, attrs) {
    if (this.#skipping) return;
    const { doc, api, attachments, near = (_, show) => show(), changed } = this.context;
    const url = String(src ?? '').replace(/[\u0000-\u001f]/g, '').trim();
    const node = el('img');
    node.alt = alt;
    node.draggable = false;
    if (attrs.get('title')) node.title = attrs.get('title');
    size(node, attrs);
    this.#at.append(node);
    const instead = (why, href = '') => node.replaceWith(missingImage(alt, url, why, href));

    if (DATA_IMAGE.test(url)) {
      node.src = url;
      return;
    }
    const attached = /^attachment:(.+)$/i.exec(url);
    if (attached) {
      const data = attachments?.(decodeUrl(attached[1]));
      if (data) node.src = data;
      else instead('This picture is missing from the notebook');
      return;
    }
    const target = linkTarget(url);
    if (target?.web) return instead("Pictures from the web aren't loaded. Click to copy the address", target.web);
    const path = target?.path ? resolvePath(doc.path, target.path) : null;
    if (!path) return instead("This picture isn't in this directory");
    node.addEventListener('error', () => instead("This picture can't be shown"));
    node.addEventListener('load', () => changed?.());
    near(node, async () => {
      try {
        node.src = await api.fileUrl(doc.dir, path, doc.stamp);
      } catch (err) {
        instead(String(err?.message ?? err));
      }
    });
  }
}

/** The text of an image's description, which can have Markdown in it. */
const altText = (tokens) =>
  (tokens ?? []).map((token) => (token.type === 'image' ? altText(token.children) : token.type === 'softbreak' ? ' ' : token.content)).join('');

/** A picture that isn't shown: its description and its address. */
function missingImage(alt, url, why, href) {
  const node = el('span', 'md-missing');
  if (alt) node.append(el('span', 'md-missing-alt', alt));
  // A data: address can be megabytes long.
  node.append(el('span', 'md-missing-url', url.length > 300 ? `${url.slice(0, 300)}…` : url || 'no address'));
  node.title = why;
  if (href) {
    node.dataset.href = href;
    node.tabIndex = 0;
  }
  return node;
}

/** Makes `node` a link, if `href` is one to follow. There's no real `href`, so it can't navigate. */
function asLink(node, href, title) {
  const target = linkTarget(href);
  if (!target) return;
  node.dataset.href = href;
  node.tabIndex = 0;
  node.setAttribute('role', 'link');
  const where = target.web ? `${target.web}\nClick to copy the link` : decodeUrl(href);
  node.title = title ? `${title}\n${where}` : where;
}

/** An allowed HTML element with the attributes that are harmless and make a difference. */
function htmlElement({ tag, attrs }) {
  const node = document.createElement(tag);
  const title = attrs.get('title');
  if (title) node.title = title;
  if (tag === 'a') asLink(node, attrs.get('href'), title);
  if (tag === 'details') node.open = attrs.has('open');
  if (tag === 'ol' && /^\d{1,9}$/.test(attrs.get('start') ?? '')) node.start = Number(attrs.get('start'));
  if (tag === 'td' || tag === 'th') {
    for (const name of ['colspan', 'rowspan']) {
      if (/^\d{1,3}$/.test(attrs.get(name) ?? '')) node.setAttribute(name, attrs.get(name));
    }
  }
  const align = attrs.get('align')?.toLowerCase();
  if (['left', 'center', 'right', 'justify'].includes(align)) node.style.textAlign = align;
  const name = attrs.get('id') || attrs.get('name');
  if (name) node.dataset.name = name;
  return node;
}

function size(node, attrs) {
  for (const name of ['width', 'height']) {
    const value = /^(\d{1,4})(px|%)?$/.exec(attrs.get(name)?.trim() ?? '');
    if (value) node.style[name] = `${value[1]}${value[2] ?? 'px'}`;
  }
  const align = attrs.get('align')?.toLowerCase();
  if (align === 'left' || align === 'right') node.style.float = align;
}

/**
 * Markdown as an element, read-only, with its links working. `context`: { doc, api, host } and
 *   near(node, show)   calls `show` when `node` comes near the view; without it, at once
 *   changed()          something was filled in later: colors, a picture, a diagram
 *   attachments(name)  a data: URL for `attachment:name`
 *   headings()         where `#heading` links look, if not only in this text
 *   scroller()         what scrolls; else the closest [data-scrolls]
 */
export function renderMarkdown(text, context) {
  const root = el('div', 'md-body');
  const lines = new Lines(String(text ?? ''));
  const blocks = topBlocks(parser().parse(lines.text, {}), 0, lines);
  carryTags(blocks);
  const renderer = new Renderer(root, context);
  for (const block of blocks) renderer.block(block.tokens);
  wireLinks(root, context);
  return root;
}

/** HTML alone, like a notebook's output, by the same rules: allowed tags, no scripts, no network. */
export function renderHtml(text, context) {
  const root = el('div', 'md-body');
  const token = { type: 'html_block', content: String(text ?? ''), nesting: 0 };
  new Renderer(root, context).block([token]);
  wireLinks(root, context);
  return root;
}

/** `near(node, show)`: calls `show` once, when `node` is about to come into view in `scroller`. */
export function createNear(scroller) {
  const waiting = new WeakMap();
  const observer = new IntersectionObserver(
    (entries) => {
      for (const { target, isIntersecting } of entries) {
        if (!isIntersecting) continue;
        observer.unobserve(target);
        waiting.get(target)?.();
        waiting.delete(target);
      }
    },
    { root: scroller, rootMargin: '700px 0px' },
  );
  const near = (node, show) => {
    waiting.set(node, show);
    observer.observe(node);
  };
  near.stop = () => observer.disconnect();
  return near;
}

// ------------------------------------------------------------------------------------------ find

const INLINE = new Set(
  'A ABBR B CITE CODE DEL DFN EM I INS KBD MARK Q S SAMP SMALL SPAN STRIKE STRONG SUB SUP TT U VAR'.split(' '),
);
const MAX_MATCHES = 5000;

/** The text shown in `root`, one run per paragraph, cell or code block, and which nodes it's in. */
function textRuns(root) {
  const runs = [];
  let run = null;
  const walk = (parent) => {
    for (const node of parent.childNodes) {
      if (node.nodeType === Node.TEXT_NODE) {
        if (!run) runs.push((run = { text: '', nodes: [] }));
        run.nodes.push({ node, at: run.text.length });
        run.text += node.data;
      } else if (node.nodeType === Node.ELEMENT_NODE && !node.hidden && !node.classList.contains('md-editor')) {
        const inline = INLINE.has(node.tagName);
        if (!inline) run = null;
        walk(node);
        if (!inline) run = null;
      }
    }
  };
  walk(root);
  return runs;
}

/** Every place `query` is in `root`, as ranges. A space in it also matches a line break. */
function findRanges(root, query) {
  const words = query.trim().split(/\s+/).map((word) => word.replace(/[\\^$.*+?()[\]{}|/-]/g, '\\$&'));
  if (!words[0]) return [];
  const pattern = new RegExp(words.join('\\s+'), 'gi');
  const ranges = [];
  for (const { text, nodes } of textRuns(root)) {
    let n = 0;
    for (const match of text.matchAll(pattern)) {
      if (ranges.length === MAX_MATCHES) return ranges;
      const place = (at) => {
        while (n + 1 < nodes.length && nodes[n + 1].at <= at) n += 1;
        return [nodes[n].node, at - nodes[n].at];
      };
      const range = new Range();
      range.setStart(...place(match.index));
      const [node, at] = place(match.index + match[0].length - 1);
      range.setEnd(node, at + 1);
      ranges.push(range);
    }
  }
  return ranges;
}

/**
 * Ctrl+F for a viewer: a small bar in `element` that searches the text shown in `root` and scrolls
 * `scroller`. Call refresh() after the text changed, and stop() at the end.
 */
export function createFinder({ element, root, scroller }) {
  let ranges = [];
  let current = -1;
  let timer = 0;

  const bar = el('div', 'md-find');
  bar.setAttribute('role', 'search');
  bar.hidden = true;
  const input = el('input', 'text-input');
  input.type = 'text';
  input.placeholder = 'Find';
  input.spellcheck = false;
  input.setAttribute('aria-label', 'Find in this page');
  const count = el('span', 'md-find-count');
  count.setAttribute('role', 'status');
  const tool = (name, title, onClick) => {
    const node = button('icon-button', null, title, onClick);
    node.setAttribute('aria-label', title);
    node.append(icon(name, 'button-svg'));
    return node;
  };
  const previous = tool('chevron', 'Previous match (Shift+Enter)', () => step(-1));
  previous.classList.add('md-find-previous');
  const next = tool('chevron', 'Next match (Enter)', () => step(1));
  next.classList.add('md-find-next');
  bar.append(input, count, previous, next, tool('close', 'Close (Esc)', () => close()));
  element.append(bar);

  const mark = () => {
    if (window.Highlight) {
      CSS.highlights.set('md-find', new Highlight(...ranges));
      const now = new Highlight(...ranges.slice(current, current + 1));
      now.priority = 1;
      CSS.highlights.set('md-find-current', now);
    }
    const total = ranges.length === MAX_MATCHES ? `${MAX_MATCHES}+` : ranges.length;
    count.textContent = !input.value.trim() ? '' : total ? `${current + 1} of ${total}` : 'No matches';
    bar.classList.toggle('none', Boolean(input.value.trim()) && !total);
    previous.disabled = next.disabled = !total;
  };

  const show = () => {
    const range = ranges[current];
    if (!range) return;
    const parent = range.startContainer.parentElement;
    openAround(parent);
    stayAt(scroller, () => {
      const view = scroller.getBoundingClientRect();
      const at = range.getBoundingClientRect();
      if (ranges[current] === range && at.height && (at.top < view.top + 50 || at.bottom > view.bottom - 20)) {
        scroller.scrollTop += at.top - view.top - view.height / 3;
      }
    });
    const place = range.getBoundingClientRect();
    // A long line of code or a wide table scrolls by itself.
    const wide = parent.closest('.md-code, .md-table, .nb-text');
    if (wide) {
      const box = wide.getBoundingClientRect();
      if (place.left < box.left || place.right > box.right) wide.scrollLeft += place.left - box.left - box.width / 3;
    }
  };

  const search = (from) => {
    ranges = findRanges(root, input.value);
    current = ranges.length ? from() : -1;
    mark();
  };
  const fromView = () => {
    const top = scroller.getBoundingClientRect().top;
    return Math.max(0, ranges.findIndex((range) => range.getBoundingClientRect().bottom > top));
  };
  const step = (by) => {
    if (!ranges.length) return;
    current = (current + by + ranges.length) % ranges.length;
    mark();
    show();
  };
  const close = () => {
    if (bar.hidden) return;
    bar.hidden = true;
    ranges = [];
    CSS.highlights?.delete('md-find');
    CSS.highlights?.delete('md-find-current');
    scroller.focus({ preventScroll: true });
  };
  const open = () => {
    const chosen = String(getSelection()).trim();
    if (chosen && !chosen.includes('\n') && root.contains(getSelection().anchorNode)) input.value = chosen;
    bar.hidden = false;
    input.focus();
    input.select();
    search(fromView);
  };

  input.addEventListener('input', () => {
    search(fromView);
    show();
  });
  bar.addEventListener('keydown', (event) => {
    if (event.isComposing) return;
    if (event.key === 'Escape') close();
    else if (event.key === 'Enter' && event.target === input) step(event.shiftKey ? -1 : 1);
    else return;
    event.preventDefault();
    event.stopPropagation();
  });
  const onKey = (event) => {
    const find = event.key.toLowerCase() === 'f' && event.ctrlKey && !event.shiftKey && !event.altKey;
    if (find) open();
    else if (event.key === 'F3' && !bar.hidden) step(event.shiftKey ? -1 : 1);
    else return;
    event.preventDefault();
    event.stopPropagation();
  };
  element.addEventListener('keydown', onKey);

  return {
    refresh() {
      if (bar.hidden) return;
      clearTimeout(timer);
      timer = setTimeout(() => {
        const at = current;
        if (!bar.hidden) search(() => Math.min(Math.max(at, 0), ranges.length - 1));
      }, 120);
    },
    stop() {
      clearTimeout(timer);
      if (!bar.hidden) {
        CSS.highlights?.delete('md-find');
        CSS.highlights?.delete('md-find-current');
      }
    },
  };
}

/** A viewer's element: takes the keyboard, scrolls, and Ctrl+A selects only what's in it. */
export function createScroller(className, content) {
  const scroller = el('div', className);
  scroller.dataset.scrolls = '';
  scroller.tabIndex = 0;
  scroller.addEventListener('keydown', (event) => {
    if (event.key.toLowerCase() !== 'a' || !event.ctrlKey || event.shiftKey || event.altKey) return;
    if (event.target.matches('input, textarea')) return;
    event.preventDefault();
    getSelection().selectAllChildren(content);
  });
  return scroller;
}

// -------------------------------------------------------------------------------------- the page

/** What the + menu adds. `select` is what typing replaces. */
const TEMPLATES = [
  { value: 'text', label: 'Text', text: 'Text', select: 'Text' },
  { value: 'heading', label: 'Heading', text: '## Heading', select: 'Heading' },
  { value: 'list', label: 'List', text: '- First\n- Second', select: 'First' },
  { value: 'tasks', label: 'Tasks', text: '- [ ] First\n- [ ] Second', select: 'First' },
  { value: 'table', label: 'Table', text: '| Name | Value |\n| --- | --- |\n| First | 1 |', select: 'Name' },
  { value: 'code', label: 'Code', text: '```js\ncode\n```', select: 'code' },
  { value: 'callout', label: 'Callout', text: '> [!NOTE]\n> Text', select: 'Text' },
  { value: 'toggle', label: 'Toggle', text: '<details>\n<summary>Title</summary>\n\nText\n\n</details>', select: 'Title' },
  { value: 'mermaid', label: 'Mermaid diagram', text: '```mermaid\nflowchart LR\n  A[Start] --> B[End]\n```', select: 'Start' },
];

const HEADINGS = 'h1, h2, h3, h4, h5, h6';
const NARROW = 700; // px: the contents cover the page instead of standing beside it

/** An icon button for the document's bar. `text` until icons.js has the icon. */
function toolButton(name, text, title, onClick) {
  const node = button('icon-button', null, title, onClick);
  node.append(icon(name, 'button-svg') ?? text);
  node.setAttribute('aria-label', title);
  return node;
}

class Page {
  #doc;
  #host;
  #context;
  #near;
  #finder;

  #lines = null; // what's drawn
  #readOnly = false;
  #references = '';
  #units = [];
  #blocks = new WeakMap(); // block element -> { unit, from, to }
  #drawing = false;

  /** The open editor: { mode: 'replace' | 'after', el, source, line, box, input, note }. el: null when its block is gone. */
  #edit = null;
  #pressed = null; // what the pointer went down on, until it's up again
  #afterPress = null;

  #narrow = null;
  #heads = [];
  #outline = ''; // which headings the contents show
  #closed = new Set(); // closed parts of the contents, by heading
  #hovered = null;
  #frame = 0;

  constructor({ doc, api, host }) {
    this.#doc = doc;
    this.#host = host;

    this.article = el('article', 'md-body md-page');
    this.scroller = createScroller('md-scroll', this.article);
    this.element = el('div', 'md-view');
    this.contents = el('nav', 'md-contents');
    this.contents.setAttribute('aria-label', 'Table of contents');
    this.contents.hidden = true; // until it's known if there's room: see #fit
    this.empty = el('div', 'md-empty');
    this.sheet = el('div', 'md-sheet');
    this.sheet.append(this.empty, this.article, this.#makeGrip());
    this.scroller.append(this.sheet);
    this.element.append(this.contents, this.scroller);

    this.contentsButton = toolButton('outline', '☰', 'Table of contents', () => this.#toggleContents());
    this.frontButton = toolButton('frontMatter', '---', 'Front matter', () => this.#toggleFrontMatter());

    this.#near = createNear(this.scroller);
    this.#finder = createFinder({ element: this.element, root: this.article, scroller: this.scroller });
    this.#context = { doc, api, host, near: this.#near, changed: () => this.#finder.refresh() };
    wireLinks(this.article, { doc, host });
    this.#listen();
    this.draw();
    this.resizer = new ResizeObserver(() => this.#fit());
    this.resizer.observe(this.element);
  }

  #listen() {
    const { article, scroller } = this;
    article.addEventListener('dblclick', (event) => {
      if (event.target.closest('a, button, input, textarea, .md-editor')) return;
      const block = event.target.closest('.md-block');
      if (block) this.#editBlock(block, String(getSelection()).trim());
    });
    article.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter' || event.ctrlKey || event.altKey || event.shiftKey || event.isComposing) return;
      if (!event.target.classList.contains('md-block')) return;
      event.preventDefault();
      this.#editBlock(event.target);
    });
    article.addEventListener('change', (event) => {
      if (event.target.classList.contains('md-check')) this.#tick(event.target);
    });
    scroller.addEventListener('pointerover', (event) => {
      const block = event.target.closest?.('.md-block');
      if (block) this.#hover(block);
    });
    scroller.addEventListener('pointerleave', () => this.#hover(null));
    article.addEventListener('focusin', (event) => {
      if (event.target.classList.contains('md-block') && event.target.matches(':focus-visible')) this.#hover(event.target);
    });
    scroller.addEventListener('scroll', () => {
      if (this.contents.hidden || this.#frame) return;
      this.#frame = requestAnimationFrame(() => {
        this.#frame = 0;
        this.#markHeading();
      });
    });
    // `toggle` doesn't bubble. Opening something moves what's below it.
    article.addEventListener('toggle', () => this.#hover(null), true);

    // A click that takes the focus from the editor has to land where the user aimed: saving
    // redraws, so it waits for the button to be up again.
    this.scroller.addEventListener('pointerdown', (event) => {
      this.#pressed = event.target;
    }, true);
    this.release = () => {
      if (!this.#pressed) return;
      setTimeout(() => {
        this.#pressed = null;
        const save = this.#afterPress;
        this.#afterPress = null;
        save?.();
      });
    };
    window.addEventListener('pointerup', this.release, true);
    window.addEventListener('pointercancel', this.release, true);
  }

  destroy() {
    if (this.#edit && !this.commit()) this.#host.copy(this.#edit.input.value, "the text that couldn't be saved");
    window.removeEventListener('pointerup', this.release, true);
    window.removeEventListener('pointercancel', this.release, true);
    cancelAnimationFrame(this.#frame);
    this.resizer.disconnect();
    this.#near.stop();
    this.#finder.stop();
  }

  // ------------------------------------------------------------------------------- drawing

  /** Show doc.text. Units that didn't change stay as they are, so nothing flickers or scrolls. */
  draw() {
    const text = this.#doc.text ?? '';
    const readOnly = Boolean(this.#doc.readOnly);
    if (this.#lines?.text === text && this.#readOnly === readOnly) return;
    const lines = new Lines(text);
    const { units, references } = readPage(lines);
    const old = this.#readOnly === readOnly && this.#references === references ? this.#units : [];
    const gone = new Set(this.#units);
    const typing = this.#edit && document.activeElement === this.#edit.input;
    const back = this.#holdScroll();
    const opened = this.#openDetails();

    this.#drawing = true; // moving the editor takes its focus: that isn't the user leaving it
    this.#lines = lines;
    this.#readOnly = readOnly;
    this.#references = references;
    this.#units = units;
    this.article.classList.toggle('editable', !readOnly);
    reuseUnits(old, units, (unit) => gone.delete(unit));
    for (const unit of gone) for (const node of unit.nodes) node.remove();
    let next = this.article.firstChild;
    for (const unit of units) {
      if (!unit.nodes) this.#render(unit);
      unit.blocks.forEach((block) => {
        if (block.el) this.#blocks.set(block.el, { unit, from: unit.start + block.from, to: unit.start + block.to });
      });
      for (const node of unit.nodes) {
        while (next === this.#edit?.box) next = next.nextSibling;
        if (node === next) next = next.nextSibling;
        else this.article.insertBefore(node, next);
      }
    }
    opened();
    this.#followEdit(typing);
    this.#drawing = false;

    this.#hover(null);
    this.#drawFrontMatter();
    this.#drawEmpty();
    this.#drawContents();
    back();
    this.#finder.refresh();
  }

  #render(unit) {
    const into = document.createDocumentFragment();
    unit.tasks = [];
    if (unit.front) {
      const block = el('div', 'md-block md-front');
      const code = el('code', '', unit.key.slice(unit.key.indexOf('\n') + 1).split('\n').slice(1, -1).join('\n'));
      const pre = el('pre');
      pre.append(code);
      block.append(pre);
      into.append(block);
      unit.blocks[0].el = block;
    } else {
      const onTask = (box, line) => unit.tasks.push({ box, line: line + unit.base - unit.start });
      const context = { ...this.#context, onTask: this.#readOnly ? null : onTask };
      const renderer = new Renderer(into, context);
      for (const block of unit.blocks) {
        block.el = renderer.block(block.tokens);
        block.tokens = null; // drawn: they'd only take memory
      }
    }
    if (!this.#readOnly) for (const { el: node } of unit.blocks) if (node) node.tabIndex = 0;
    unit.nodes = [...into.childNodes];
  }

  /** Remembers which block is at the top of the view. Returns a function that scrolls it back there. */
  #holdScroll() {
    const top = this.scroller.getBoundingClientRect().top;
    if (!this.scroller.scrollTop) return () => {};
    const nodes = this.#units.flatMap((unit) => unit.nodes).filter((node) => !node.hidden);
    let low = 0;
    let high = nodes.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (nodes[middle].getBoundingClientRect().bottom > top) high = middle;
      else low = middle + 1;
    }
    // The one at the top may be what changed: any of its neighbors will do.
    const near = [...nodes.slice(low, low + 40), ...nodes.slice(Math.max(0, low - 40), low).reverse()]
      .map((node) => ({ node, was: node.getBoundingClientRect().top }));
    const was = this.scroller.scrollTop;
    return () => {
      const kept = near.find(({ node }) => node.isConnected && !node.hidden);
      if (kept) this.scroller.scrollTop += kept.node.getBoundingClientRect().top - kept.was;
      else this.scroller.scrollTop = was;
    };
  }

  /** Remembers which `<details>` the user opened or closed, by title. Returns a function that does it again. */
  #openDetails() {
    const all = () => {
      const seen = new Map();
      return [...this.article.querySelectorAll('details')].map((node) => {
        const title = node.querySelector('summary')?.textContent ?? '';
        seen.set(title, (seen.get(title) ?? 0) + 1);
        return [node, `${title}\n${seen.get(title)}`];
      });
    };
    const was = new Map(all().map(([node, key]) => [key, node.open]));
    if (!was.size) return () => {};
    return () => {
      for (const [node, key] of all()) if (was.has(key) && node.open !== was.get(key)) node.open = was.get(key);
    };
  }

  #drawFrontMatter() {
    const front = this.#units[0]?.front ? this.#units[0] : null;
    const hidden = this.#host.recall(this.#frontKey(), false);
    this.frontButton.hidden = !front;
    setTip(this.frontButton, hidden ? 'Show the front matter' : 'Hide the front matter');
    this.frontButton.setAttribute('aria-pressed', String(!hidden));
    if (front && this.#edit?.el !== front.blocks[0].el) front.blocks[0].el.hidden = hidden;
  }

  #frontKey() {
    return `markdown.frontMatter.hidden:${this.#doc.file}`;
  }

  #toggleFrontMatter() {
    this.#host.remember(this.#frontKey(), !this.#host.recall(this.#frontKey(), false));
    this.#drawFrontMatter();
    this.#hover(null);
  }

  #drawEmpty() {
    const shown = this.#units.some((unit) => unit.nodes.length);
    this.empty.hidden = shown || Boolean(this.#edit);
    if (this.empty.hidden) return;
    const blank = !this.#lines.text.trim();
    this.empty.replaceChildren(el('p', '', blank ? 'This file is empty.' : 'Nothing in this file shows on a page.'));
    if (!this.#readOnly) {
      const add = button('', '+ Add a block', '', () => this.#addMenu(add));
      this.empty.append(add);
    }
  }

  // --------------------------------------------------------------------------------- editing

  #makeGrip() {
    this.grip = el('div', 'md-grip');
    this.grip.hidden = true;
    const tool = (name, text, title, onClick) => {
      const node = toolButton(name, text, title, onClick);
      node.tabIndex = -1; // Enter on the block does the same
      return node;
    };
    const add = tool('plus', '+', 'Add a block below', () => this.#addMenu(add, this.#hovered));
    this.grip.append(add, tool('pencil', '✎', 'Edit this block (Enter)', () => this.#hovered && this.#editBlock(this.#hovered)));
    return this.grip;
  }

  /** The two buttons go to the block under the pointer. */
  #hover(block) {
    if (this.#readOnly || (block && !this.#blocks.has(block))) return;
    this.#hovered = block;
    this.grip.hidden = !block;
    if (!block) return;
    const top = block.getBoundingClientRect().top - this.sheet.getBoundingClientRect().top;
    this.grip.style.top = `${Math.max(2, Math.round(top) - 9)}px`;
  }

  #editBlock(node, word = '') {
    if (this.#readOnly || !this.commit()) return;
    const place = this.#blocks.get(node);
    if (!place || !node.isConnected) return; // saving the other block changed this one
    const source = this.#lines.plain(place.from, place.to);
    const at = word ? source.indexOf(word) : -1;
    const select = at >= 0 && source.indexOf(word, at + 1) < 0 ? [at, at + word.length] : [0, 0];
    this.#openEditor({ mode: 'replace', el: node, source, line: place.from }, source, select);
  }

  async #addMenu(anchor, block = null) {
    if (!this.commit()) return;
    const kind = await showMenu({ anchor, title: 'Add below', items: TEMPLATES.map(({ value, label }) => ({ value, label })) });
    const template = TEMPLATES.find(({ value }) => value === kind);
    if (!template || this.#readOnly || !this.element.isConnected || !this.commit()) return;
    const last = this.#units.flatMap((unit) => unit.blocks).findLast((one) => one.el)?.el ?? null;
    const after = block?.isConnected ? block : last;
    const place = after && this.#blocks.get(after);
    const source = place ? this.#lines.plain(place.from, place.to) : '';
    const at = template.text.indexOf(template.select);
    // Nothing is in the file until it's saved, so Esc leaves no template behind.
    this.#openEditor({ mode: 'after', el: after, source, line: place?.from ?? 0 }, template.text, [at, at + template.select.length]);
  }

  #openEditor(edit, value, [from, to]) {
    const box = el('div', 'md-editor');
    const input = el('textarea', 'text-input mono');
    input.value = value;
    input.rows = Math.min(24, value.split('\n').length + 1); // where `field-sizing` isn't known
    input.spellcheck = false;
    input.setAttribute('aria-label', 'Markdown of this block');
    const note = el('span', 'md-editor-note');
    const foot = el('div', 'md-editor-foot');
    const cancel = button('', 'Cancel', 'Leave the block as it was (Esc)', () => this.#cancel());
    const save = button('primary', 'Save', 'Save this block (Ctrl+Enter)', () => this.commit(true));
    foot.append(note, cancel, save);
    foot.addEventListener('mousedown', (event) => event.preventDefault()); // the text keeps the focus
    box.append(input, foot);
    this.#edit = { ...edit, box, input, note, start: value };
    box.addEventListener('keydown', (event) => this.#onEditorKey(event));
    box.addEventListener('focusout', (event) => {
      if (this.#drawing || this.#edit?.box !== box || box.contains(event.relatedTarget)) return;
      const save = () => this.#edit?.box === box && this.commit();
      if (this.#pressed) this.#afterPress = () => this.#keepInPlace(save);
      else save();
    });
    this.#hover(null);
    this.empty.hidden = true;
    this.#placeEditor();
    input.focus({ preventScroll: true });
    input.setSelectionRange(from, to);
    box.scrollIntoView({ block: 'nearest' });
  }

  #onEditorKey(event) {
    if (event.isComposing) return;
    const { input } = this.#edit;
    const key = event.key.toLowerCase();
    if (key === 'escape') this.#cancel();
    else if (key === 'enter' && event.ctrlKey) this.commit(true);
    else if (key === 's' && event.ctrlKey && !event.shiftKey) {
      // The file is saved by whoever is above: the event goes on.
      event.preventDefault();
      this.commit(true);
      return;
    } else if (key === 'tab' && event.target === input && !event.ctrlKey && !event.altKey) indent(input, event.shiftKey);
    else return;
    event.preventDefault();
    event.stopPropagation();
  }

  /** The editor stands in for its block, or after it. A block with others inside stays visible. */
  #placeEditor() {
    const { mode, el: node, box } = this.#edit;
    if (!node) {
      if (!box.isConnected) this.article.append(box);
      return;
    }
    const inside = node.querySelector('.md-block');
    let before = node;
    if (mode === 'after') before = inside ?? node.nextSibling;
    else node.hidden = !inside;
    if (before === box || (before && box.nextSibling === before && box.parentNode === before.parentNode)) return;
    if (before) before.before(box);
    else node.after(box);
  }

  /** After a redraw: find the edited block again by its source, and put the editor back. */
  #followEdit(typing) {
    const edit = this.#edit;
    if (!edit) return;
    if (!edit.el?.isConnected) {
      const same = this.#units
        .flatMap((unit) => unit.blocks)
        .filter((block) => block.el && this.#sourceOf(block.el) === edit.source)
        .map((block) => ({ node: block.el, far: Math.abs(this.#blocks.get(block.el).from - edit.line) }));
      const lost = Boolean(edit.source) || edit.mode === 'replace';
      edit.el = same.sort((a, b) => a.far - b.far)[0]?.node ?? null;
      edit.gone = !edit.el && lost;
    }
    if (edit.el) edit.line = this.#blocks.get(edit.el).from;
    edit.note.textContent = edit.gone ? 'This block changed or is gone from the file.' : '';
    edit.box.classList.toggle('gone', Boolean(edit.gone));
    const { selectionStart, selectionEnd, scrollTop } = edit.input;
    this.#placeEditor();
    if (!typing || document.activeElement === edit.input) return;
    edit.input.focus({ preventScroll: true });
    edit.input.setSelectionRange(selectionStart, selectionEnd);
    edit.input.scrollTop = scrollTop;
  }

  #sourceOf(node) {
    const { from, to } = this.#blocks.get(node);
    return this.#lines.plain(from, to);
  }

  #closeEditor() {
    const { el: node, box } = this.#edit;
    this.#edit = null;
    if (node) node.hidden = false;
    box.remove();
    this.#drawFrontMatter();
    this.#drawEmpty();
  }

  #cancel() {
    const { el: node } = this.#edit;
    this.#closeEditor();
    this.#focusBlock(node);
  }

  #focusBlock(node) {
    if (!node?.isConnected || node.hidden) return this.focus();
    node.focus({ preventScroll: true });
    // Only its start has to be in view: a long block would jump to its end.
    const top = node.getBoundingClientRect().top - this.scroller.getBoundingClientRect().top;
    if (top < 0 || top > this.scroller.clientHeight - 24) node.scrollIntoView({ block: 'start' });
  }

  /**
   * Save the block being edited, if there is one. Only its lines change. False when it can't be
   * saved because the block isn't in the file anymore: the text then stays in the editor.
   */
  commit(refocus = false) {
    if (!this.#edit) return true;
    this.draw(); // the file may have changed since the last update()
    const { mode, el: node, gone, input, line, start } = this.#edit;
    const value = input.value.replace(/\s+$/, (end) => end.split('\n')[0]); // no blank lines at the end
    const empty = !value.trim();
    if (gone && value === start) {
      this.#closeEditor(); // nothing was typed, so nothing is lost
      return true;
    }
    if (gone || this.#readOnly || this.#doc.locked) {
      const why = gone ? 'The block you edited changed or is gone from the file' : "This file can't be changed now";
      this.#host.message(`${why}, so your text isn't saved. It's still there: copy it, or press Esc to drop it.`, 'warn');
      return false;
    }
    const lines = this.#lines;
    const { from, to } = node ? this.#blocks.get(node) : { from: 0, to: lines.end };
    let text = lines.text;
    let at = line;
    if (mode === 'after') {
      if (!empty) text = lines.insertAfter(to, value);
      at = to + 1;
    } else if (empty) text = lines.remove(from, to);
    else if (value !== start) text = lines.replace(from, to, value);
    this.#closeEditor();
    if (text !== lines.text) {
      this.#host.edit(this.#doc, text);
      this.draw();
    }
    if (refocus) this.#focusBlock(this.#blockAt(at));
    return true;
  }

  goTo(anchor) {
    goToAnchor(anchor, { root: this.article, scroller: this.scroller, host: this.#host });
  }

  /** Whether something was typed in the open editor that isn't in the file yet. */
  get editing() {
    return Boolean(this.#edit) && this.#edit.input.value !== this.#edit.start;
  }

  #blockAt(line) {
    const all = this.#units.flatMap((unit) => unit.blocks).filter((block) => block.el);
    return all.find((block) => this.#blocks.get(block.el).to > line)?.el ?? all.at(-1)?.el ?? null;
  }

  /** Run `change` and scroll so that what the pointer is on stays under it. */
  #keepInPlace(change) {
    const node = this.#pressedBlock;
    const was = node?.getBoundingClientRect().top;
    change();
    if (node?.isConnected) this.scroller.scrollTop += node.getBoundingClientRect().top - was;
  }

  get #pressedBlock() {
    const over = this.article.querySelector('.md-block:hover');
    return over?.querySelector('.md-block:hover') ?? over;
  }

  /** A click on a task changes one character of the file. */
  #tick(box) {
    const { checked } = box;
    if (this.#readOnly || !this.commit()) {
      box.checked = !checked;
      return;
    }
    this.draw();
    const unit = this.#units.find((one) => one.tasks.some((task) => task.box === box));
    if (!unit) {
      this.#host.message('The file just changed. Click the task again.', 'warn');
      return;
    }
    const lines = this.#lines;
    const line = unit.start + unit.tasks.find((task) => task.box === box).line;
    const at = lines.text.slice(lines.starts[line], lines.ends[line]).search(/\[[ xX]\]/) + lines.starts[line] + 1;
    const text = lines.text.slice(0, at) + (checked ? 'x' : ' ') + lines.text.slice(at + 1);
    // The box already shows it, so the list needn't be drawn again (and it keeps the focus).
    const { key } = unit;
    const end = unit.start + unit.blocks.at(-1).to;
    unit.key = new Lines(text).plain(unit.start, end);
    this.#host.edit(this.#doc, text);
    if (this.#doc.text === text) return this.draw();
    unit.key = key;
    box.checked = !checked;
  }

  // -------------------------------------------------------------------------------- contents

  /** The panel has another width. Contents left open stand beside the page, but never cover it. */
  #fit() {
    if (!this.element.clientWidth) return; // not shown now
    const narrow = this.element.clientWidth < NARROW;
    if (narrow !== this.#narrow) {
      this.#narrow = narrow;
      this.contents.hidden = narrow || !this.#host.recall('markdown.contents', false);
      this.#drawContents();
    } else if (!this.contents.hidden) this.#markHeading();
    this.#hover(this.#hovered); // lines wrap elsewhere now
  }

  #toggleContents() {
    this.contents.hidden = !this.contents.hidden;
    if (!this.#narrow) this.#host.remember('markdown.contents', !this.contents.hidden);
    this.#drawContents();
    this.#hover(null);
  }

  #drawContents() {
    this.#heads = [...this.article.querySelectorAll(HEADINGS)].filter((node) => node.textContent.trim());
    this.contentsButton.hidden = !this.#heads.length;
    this.contentsButton.setAttribute('aria-pressed', String(!this.contents.hidden));
    if (this.contents.hidden) return;
    const heads = this.#heads.map((node) => ({ level: Number(node.tagName[1]), text: node.textContent.trim() }));
    const outline = JSON.stringify(heads);
    if (outline === this.#outline) return this.#markHeading();
    this.#outline = outline;
    const top = Math.min(...heads.map(({ level }) => level));
    const list = el('div', 'md-contents-list');
    heads.forEach(({ level, text }, i) => {
      const row = el('div', 'md-contents-row');
      row.style.setProperty('--depth', level - top);
      const parent = heads[i + 1]?.level > level;
      const fold = button('md-contents-fold', null, '', () => {
        if (!this.#closed.delete(text)) this.#closed.add(text);
        this.#foldContents();
      });
      fold.setAttribute('aria-label', `Show or hide what's under ${text}`);
      fold.append(icon('chevron', 'button-svg'));
      fold.classList.toggle('none', !parent);
      fold.disabled = !parent;
      const go = button('md-contents-link', text, text, () => {
        if (this.#narrow) this.#toggleContents(); // they cover the page
        scrollTo(this.scroller, this.#heads[i]);
        this.scroller.focus({ preventScroll: true });
      });
      row.append(fold, go);
      list.append(row);
    });
    this.contents.replaceChildren(heads.length ? list : el('p', 'md-contents-none', 'No headings'));
    this.#foldContents();
    this.#markHeading();
  }

  #foldContents() {
    let under = Infinity; // hide what's deeper than this
    [...this.contents.querySelectorAll('.md-contents-row')].forEach((row, i) => {
      const level = Number(this.#heads[i].tagName[1]);
      if (level <= under) under = Infinity;
      row.hidden = level > under;
      const closed = this.#closed.has(this.#heads[i].textContent.trim());
      row.classList.toggle('closed', closed);
      if (closed && under === Infinity) under = level;
    });
  }

  /** The heading of what's at the top of the view. */
  #markHeading() {
    const top = this.scroller.getBoundingClientRect().top + 40;
    let low = 0;
    let high = this.#heads.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (this.#heads[middle].getBoundingClientRect().top <= top) low = middle + 1;
      else high = middle;
    }
    this.contents.querySelectorAll('.md-contents-row').forEach((row, i) => row.classList.toggle('current', i === low - 1));
  }

  focus() {
    this.scroller.focus({ preventScroll: true });
  }
}

/** Units with the same source take over what's on the page: same start, same end, then the rest in order. */
function reuseUnits(old, units, taken) {
  const take = (from, to) => {
    to.nodes = from.nodes;
    to.tasks = from.tasks;
    to.blocks.forEach((block, i) => {
      block.el = from.blocks[i].el;
      block.tokens = null;
    });
    taken(from);
  };
  const most = Math.min(old.length, units.length);
  let head = 0;
  while (head < most && old[head].key === units[head].key) take(old[head], units[head++]);
  let tail = 0;
  while (tail < most - head && old.at(-1 - tail).key === units.at(-1 - tail).key) {
    take(old.at(-1 - tail), units.at(-1 - tail));
    tail += 1;
  }
  const rest = new Map();
  for (const unit of old.slice(head, old.length - tail)) {
    if (!rest.has(unit.key)) rest.set(unit.key, []);
    rest.get(unit.key).push(unit);
  }
  for (const unit of units.slice(head, units.length - tail)) {
    const same = rest.get(unit.key)?.shift();
    if (same) take(same, unit);
  }
}

/** Tab and Shift+Tab: two spaces, for the selected lines or at the cursor. Ctrl+Z takes it back. */
function indent(input, less) {
  const { value, selectionStart: from, selectionEnd: to } = input;
  if (!less && from === to) return void document.execCommand('insertText', false, '  ');
  const start = value.lastIndexOf('\n', from - 1) + 1;
  const end = value.indexOf('\n', Math.max(from, to - 1));
  const lines = value.slice(start, end < 0 ? value.length : end);
  const now = less ? lines.replace(/^ {1,2}/gm, '') : lines.replace(/^(?=.)/gm, '  ');
  if (now === lines) return;
  input.setSelectionRange(start, start + lines.length);
  document.execCommand('insertText', false, now);
  if (from === to) input.setSelectionRange(Math.max(start, from - (lines.length - now.length)), Math.max(start, from - (lines.length - now.length)));
  else input.setSelectionRange(start, start + now.length);
}

/**
 * A Markdown file as a page. Besides what every viewer has: commit() saves the block being edited
 * (false when it can't); call it before the document is saved or closed. `editing` is true while
 * that block has changes.
 */
export function createPage({ doc, api, host }) {
  const page = new Page({ doc, api, host });
  return {
    element: page.element,
    tools: [page.contentsButton, page.frontButton],
    update: () => page.draw(),
    focus: () => page.focus(),
    commit: () => page.commit(),
    goTo: (anchor) => page.goTo(anchor),
    get editing() {
      return page.editing;
    },
    destroy: () => page.destroy(),
  };
}
