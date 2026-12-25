// A Jupyter notebook (.ipynb, format 4) to read: its cells and the outputs saved in it
// (specs/files/spec.md, B41). Nothing in it is run, and an output's HTML goes through the same tag
// reader as HTML in Markdown.

import { createFinder, createNear, createScroller, renderHtml, renderMarkdown } from './markdown.js';
import { button, el } from './reviewparts.js';

const FOLD_LINES = 40; // a longer output shows its first lines...
const SHOWN_LINES = 25; // ...this many, and a button for the rest
const FOLD_ROWS = 30; // the same for a table's rows

/** The notebook in `text`, or null when it isn't one that can be shown. */
function parse(text) {
  // Only what looks like an object: a big file of something else isn't worth parsing.
  if (!/^\s*\{/.test(text ?? '')) return null;
  try {
    const book = JSON.parse(text);
    return Array.isArray(book.cells) && Number(book.nbformat) >= 4 ? book : null;
  } catch {
    return null;
  }
}

/** Whether `text` is a notebook this viewer can show (format 4, which is from 2015). */
export function isNotebook(text) {
  return parse(text) !== null;
}

/** Notebooks save text as one string or as a list of lines. */
const joined = (value) => (Array.isArray(value) ? value.join('') : typeof value === 'string' ? value : '');

/** Text a program printed: without colors and cursor moves, and progress bars as they ended up. */
function plainOutput(text) {
  return text
    .replace(/\u001b(?:\[[0-?]*[ -/]*[@-~]|\][^\u0007\u001b]*(?:\u0007|\u001b\\)|[@-Z\\-_])/g, '')
    .replace(/\r+\n/g, '\n')
    .replace(/^.*\r(?=[^\n])/gm, '')
    .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, '');
}

/** Cell magics that hold another language. */
const MAGICS = { bash: 'shell', sh: 'shell', script: 'shell', javascript: 'javascript', js: 'javascript', html: 'html', svg: 'xml', sql: 'sql', perl: 'perl', ruby: 'ruby', latex: 'latex', markdown: 'markdown', writefile: '' };

const IMAGES = ['image/png', 'image/jpeg', 'image/svg+xml', 'image/gif', 'image/webp'];

/** A saved picture as a data: URL, or null. In an <img>, an SVG can't run or load anything. */
function imageUrl(type, value) {
  const data = joined(value);
  if (!data) return null;
  if (type !== 'image/svg+xml') return `data:${type};base64,${data.replace(/\s+/g, '')}`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(data)}`;
}

export function createNotebook({ doc, api, host }) {
  const body = el('div', 'nb-cells');
  const element = el('div', 'md-view');
  const scroller = createScroller('md-scroll', body);
  scroller.append(body);
  element.append(scroller);
  const near = createNear(scroller);
  const finder = createFinder({ element, root: body, scroller });
  let text = null; // what's drawn
  let cells = []; // { key, node }

  const context = { doc, api, host, near, changed: () => finder.refresh(), headings: () => body, scroller: () => scroller };

  const update = () => {
    if (text === doc.text) return;
    text = doc.text;
    const book = parse(text);
    if (!book) {
      cells = [];
      body.replaceChildren(el('p', 'md-empty', "This file isn't a notebook that can be shown here. Open it as text."));
      return;
    }
    const top = scroller.scrollTop;
    const language = String(book.metadata?.kernelspec?.language ?? book.metadata?.language_info?.name ?? 'python').toLowerCase();
    // Cells that stayed the same keep their place, with their colors and what was unfolded.
    const old = new Map();
    for (const cell of cells) old.set(cell.key, [...(old.get(cell.key) ?? []), cell]);
    cells = book.cells.filter((cell) => cell && typeof cell === 'object').map((cell) => {
      const key = `${language}\n${JSON.stringify(cell)}`;
      return old.get(key)?.shift() ?? { key, node: cellNode(cell, language) };
    });
    const nodes = cells.map(({ node }) => node);
    if (!nodes.length) nodes.push(el('p', 'md-empty', 'This notebook has no cells.'));
    const now = new Set(nodes);
    for (const node of [...body.childNodes]) if (!now.has(node)) node.remove();
    nodes.forEach((node, i) => {
      if (body.childNodes[i] !== node) body.insertBefore(node, body.childNodes[i] ?? null);
    });
    scroller.scrollTop = top;
    finder.refresh();
  };

  const cellNode = (cell, language) => {
    const node = el('section', 'nb-cell');
    const source = joined(cell.source);
    const main = el('div', 'nb-main');
    if (cell.cell_type === 'markdown') {
      node.classList.add('markdown');
      const attachments = (name) => {
        const bundle = cell.attachments?.[name] ?? {};
        const type = IMAGES.find((one) => joined(bundle[one]));
        return type ? imageUrl(type, bundle[type]) : null;
      };
      main.append(renderMarkdown(source, { ...context, attachments }));
      node.append(main);
      return node;
    }
    const pre = el('pre', 'md-code nb-source');
    const code = el('code', '', source);
    pre.append(code);
    main.append(pre);
    if (cell.cell_type !== 'code') {
      node.classList.add('raw');
      node.append(main);
      return node;
    }
    node.classList.add('code');
    const magic = /^%%(\w+)/.exec(source)?.[1];
    const colors = magic && magic in MAGICS ? MAGICS[magic] : language;
    if (colors && source.trim()) near(pre, () => Promise.resolve(host.colorize(code, colors)).then(() => finder.refresh()));
    const number = el('div', 'nb-number', `[${cell.execution_count ?? ' '}]`);
    number.title = cell.execution_count ? `The ${ordinal(cell.execution_count)} cell that was run` : 'Not run, or not saved';
    node.append(number, main);
    const outputs = merged(Array.isArray(cell.outputs) ? cell.outputs : []).map(outputNode).filter(Boolean);
    if (outputs.length) {
      const box = el('div', 'nb-outputs');
      box.append(...outputs);
      if (cell.metadata?.collapsed === true || cell.metadata?.jupyter?.outputs_hidden === true) hidden(box, main);
      main.append(box);
    }
    return node;
  };

  /** One saved output; null when there's nothing in it to show. */
  const outputNode = (output) => {
    if (output.output_type === 'stream') return textNode(plainOutput(joined(output.text)), output.name === 'stderr' ? 'stderr' : '');
    if (output.output_type === 'error') {
      const lines = plainOutput((Array.isArray(output.traceback) ? output.traceback : []).join('\n'));
      const node = el('div', 'nb-error');
      node.append(el('div', 'nb-error-title', [output.ename, output.evalue].filter(Boolean).map((part) => plainOutput(String(part))).join(': ') || 'Error'));
      const trace = textNode(lines);
      if (trace) node.append(trace);
      return node;
    }
    return richNode(output.data ?? {});
  };

  /** The best of the forms an output was saved in: a picture, Markdown, HTML that shows something, text. */
  const richNode = (data) => {
    const plain = joined(data['text/plain']);
    const type = IMAGES.find((one) => joined(data[one]));
    if (type) {
      const img = el('img', 'nb-picture');
      img.alt = plain || 'Output';
      img.draggable = false;
      img.addEventListener('error', () => img.replaceWith(textNode(plain || "This picture can't be shown") ?? ''));
      img.src = imageUrl(type, data[type]);
      return img;
    }
    if (data['text/markdown']) return wrapped(renderMarkdown(joined(data['text/markdown']), context));
    if (data['text/html']) {
      const html = renderHtml(joined(data['text/html']), context);
      // Charts are often only a script. What they say as text is better than nothing.
      if (html.querySelector('table, img') || (html.textContent.trim() && !plain)) return wrapped(html);
    }
    if (plain) return textNode(plainOutput(plain));
    const other = joined(data['text/latex']) || (data['application/json'] !== undefined && JSON.stringify(data['application/json'], null, 2));
    if (other) return textNode(other);
    const types = Object.keys(data);
    return types.length ? el('div', 'nb-note', `An output that can't be shown here (${types.join(', ')})`) : null;
  };

  const wrapped = (html) => {
    const node = el('div', 'nb-rich');
    node.append(html);
    const table = html.querySelectorAll('tr');
    if (table.length > FOLD_ROWS) {
      const more = button('link-button nb-more', `Show all ${table.length - 1} rows`, '', () => {
        const folded = node.classList.toggle('folded');
        more.textContent = folded ? `Show all ${table.length - 1} rows` : 'Show less';
      });
      node.classList.add('folded');
      const box = el('div', 'nb-fold');
      box.append(node, more);
      return box;
    }
    return node;
  };

  const textNode = (value, tone = '') => {
    const shown = value.replace(/\n+$/, '');
    if (!shown.trim()) return null;
    const pre = el('pre', `nb-text ${tone}`.trim(), shown);
    const lines = shown.split('\n');
    if (lines.length <= FOLD_LINES) return pre;
    // Only what's shown is in the page: an output can be a hundred thousand lines.
    const start = lines.slice(0, SHOWN_LINES).join('\n');
    const label = `Show all ${lines.length.toLocaleString('en')} lines`;
    pre.textContent = start;
    let folded = true;
    const more = button('link-button nb-more', label, '', () => {
      folded = !folded;
      pre.textContent = folded ? start : shown;
      more.textContent = folded ? label : 'Show less';
      if (folded) box.scrollIntoView({ block: 'nearest' });
      finder.refresh();
    });
    const box = el('div', 'nb-fold');
    box.append(pre, more);
    return box;
  };

  update();
  return {
    element,
    tools: [],
    update,
    focus: () => scroller.focus({ preventScroll: true }),
    destroy: () => {
      near.stop();
      finder.stop();
    },
  };
}

/** Printed text comes in pieces: what follows on the same stream is one output. */
function merged(outputs) {
  const all = [];
  for (const output of outputs) {
    if (!output || typeof output !== 'object') continue;
    const last = all.at(-1);
    if (output.output_type === 'stream' && last?.output_type === 'stream' && last.name === output.name) {
      last.text = joined(last.text) + joined(output.text);
    } else {
      all.push({ ...output });
    }
  }
  return all;
}

/** Outputs the notebook was saved with closed stay closed until they're asked for. */
function hidden(box, main) {
  box.hidden = true;
  const show = button('link-button nb-more', 'Show the output', '', () => {
    box.hidden = !box.hidden;
    show.textContent = box.hidden ? 'Show the output' : 'Hide the output';
  });
  main.append(show);
}

function ordinal(n) {
  const ending = ['th', 'st', 'nd', 'rd'];
  const rest = n % 100;
  return `${n}${ending[(rest - 20) % 10] ?? ending[rest] ?? ending[0]}`;
}
