// Small pieces that the page's modules share. Text goes in through textContent only.

import { icon } from './icons.js';

export function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = String(text);
  return node;
}

export function button(className, text, title, onClick) {
  const node = el('button', className, text);
  node.type = 'button';
  if (title) node.title = title;
  node.addEventListener('click', onClick);
  return node;
}

/** A button that is only an icon. Its label is the tooltip, without the "(Ctrl+X)" or the like at its end. */
export function iconButton(name, title, onClick) {
  const node = button('icon-button', null, title, onClick);
  node.setAttribute('aria-label', title.replace(/\s*\(.*\)$/, ''));
  node.append(icon(name, 'button-svg'));
  return node;
}

/** What went wrong, to show. The backend's errors are plain strings, ready for that; the page's own are an Error. */
export function errorText(err) {
  return (typeof err === 'string' ? err : err?.message) || 'Something went wrong.';
}

export function clamp(value, low, high) {
  return Math.max(low, Math.min(value, high));
}

/** Only well-formed #RRGGBB values reach a style property. */
export function cssColor(hex) {
  return typeof hex === 'string' && /^#[0-9a-fA-F]{6}$/.test(hex) ? hex : null;
}

/** Last component of a folder path ("D:\code\api" -> "api", "C:\" -> "C:"). */
export function folderName(dir) {
  const parts = String(dir).split(/[\\/]+/).filter(Boolean);
  return parts.length ? parts[parts.length - 1] : String(dir);
}

export function readStorage(key) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function writeStorage(key, value) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Storage can be unavailable; the setting then just isn't remembered.
  }
}

/** Sets a node's text only when it changed (titles can change many times a second). */
export function setText(node, text) {
  if (node && node.textContent !== text) node.textContent = text;
}

/** A name for a workspace on `dir`: "D:\code\my app" → "my-app". */
export function suggestWorkspaceName(dir) {
  const last = String(dir).replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? '';
  return last.replace(/[^A-Za-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 64);
}

export const plural = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

export function sizeText(bytes) {
  if (bytes < 1024) return plural(bytes, 'byte');
  const mb = bytes / (1024 * 1024);
  return mb < 1 ? `${Math.round(bytes / 1024)} KB` : `${mb.toFixed(mb < 10 ? 1 : 0)} MB`;
}

/** Change kinds: the letter to show, and what it means. */
const KINDS = {
  added: ['A', 'Added'],
  modified: ['M', 'Modified'],
  deleted: ['D', 'Deleted'],
  renamed: ['R', 'Renamed'],
  copied: ['C', 'Copied'],
  typeChanged: ['T', 'Turned into another type of file'],
  untracked: ['U', 'New, not tracked by git yet'],
  repository: ['G', 'A folder with a git repository of its own'],
  conflicted: ['!', 'Has conflicts'],
};

/**
 * A file in a list. `fresh`: null, or why it deserves a look (a dot with that tooltip).
 * `actions`: buttons shown on hover.
 */
export function fileRow(file, { selected = false, comments = 0, fresh = null, actions = [] } = {}) {
  const row = el('div', `file-row${fresh ? ' fresh' : ''}`);
  row.dataset.path = file.path;
  row.setAttribute('role', 'option');
  row.setAttribute('aria-selected', String(selected));
  const [letter, meaning] = KINDS[file.kind] ?? KINDS.modified;
  row.append(el('span', `file-kind kind-${file.kind}`, letter));
  const path = file.path.replace(/\/$/, '');
  const cut = path.lastIndexOf('/');
  row.append(el('span', 'file-name', path.slice(cut + 1)), el('span', 'file-dir', cut > 0 ? path.slice(0, cut) : ''));
  if (comments) {
    const badge = el('span', 'file-comments', String(comments));
    badge.title = plural(comments, 'comment');
    row.append(badge);
  }
  if (file.added !== null || file.removed !== null) {
    const counts = el('span', 'file-counts');
    if (file.added) counts.append(el('span', 'count-added', `+${file.added}`));
    if (file.removed) counts.append(el('span', 'count-removed', `−${file.removed}`));
    row.append(counts);
  }
  if (actions.length) {
    const box = el('span', 'file-actions');
    box.append(...actions);
    row.append(box);
  }
  const dot = el('span', 'file-dot');
  row.append(dot);
  row.title = [file.path, file.oldPath ? `${meaning} from ${file.oldPath}` : meaning, fresh].filter(Boolean).join('\n');
  return row;
}

/**
 * `draw`, for a list that also redraws when nobody asked: it waits while a mouse button is down on
 * something in `list`. A row that is replaced between press and release never gets its click.
 */
export function steady(list, draw) {
  let held = false;
  let due = false;
  const redraw = () => {
    due = held;
    if (!held) draw();
  };
  const letGo = () => {
    if (!held) return;
    held = false;
    // The click comes right after this, and still needs the row.
    setTimeout(() => {
      if (due) redraw();
    });
  };
  list.addEventListener('pointerdown', (event) => {
    held = event.target !== list; // on the scroll bar or below the rows, nothing can get lost
  });
  // A drag ends with pointercancel, and switching to another program with blur.
  for (const type of ['pointerup', 'pointercancel', 'blur']) window.addEventListener(type, letGo);
  return redraw;
}

/** ↑/↓/Home/End move the selection in a list; `pick(row)` selects. */
export function listKeys(list, selector, pick) {
  list.addEventListener('keydown', (event) => {
    if (event.target !== list || event.ctrlKey || event.altKey || event.metaKey) return;
    const rows = [...list.querySelectorAll(selector)];
    const at = rows.findIndex((row) => row.getAttribute('aria-selected') === 'true');
    const next = { ArrowDown: at + 1, ArrowUp: at < 0 ? 0 : at - 1, Home: 0, End: rows.length - 1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    if (!rows[next]) return;
    rows[next].scrollIntoView({ block: 'nearest' });
    pick(rows[next]);
  });
}

/** The mouse wheel scrolls `row` sideways when it has more than there is room for. Touchpads and Shift do so by themselves. */
export function wheelSideways(row) {
  row.addEventListener(
    'wheel',
    (event) => {
      if (event.ctrlKey || event.shiftKey || event.deltaX || row.scrollWidth <= row.clientWidth) return;
      event.preventDefault();
      // Some mice send lines, not pixels.
      row.scrollLeft += event.deltaY * (event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 33 : 1);
    },
    { passive: false },
  );
}
