// Menus and confirmations, and what every dialog needs: the stack of overlays,
// the focus rules, and fields. The bigger forms are in forms.js, other questions
// in prompts.js. See README.md for the API.
//
// Everything renders into #overlay-root. Workspace names, folders and error
// strings are untrusted, so the DOM is built with createElement/textContent
// only, never innerHTML. No inline handlers (the CSP forbids them).
//
// Overlays stack. Opening anything closes a menu that's open. A dialog opened
// while another dialog is open (say the quit confirmation over the workspace
// form) sits on top of it until it closes. Only the top overlay gets keys, and
// focus can't leave it.

import { keyCaps } from './actions.js';
import { icon } from './icons.js';
import { clamp, el as make } from './parts.js';

const EDGE = 8; // keep menus this far from the window edges
export const HEX_RE = /^#[0-9a-fA-F]{6}$/;
/** Open overlays, bottom to top. */
const stack = [];
let nextId = 0;
/** A click on a menu's anchor that just closed the menu: { el, until }. */
let swallowClick = null;

/** True while a menu or dialog is open. app.js ignores its shortcuts then. */
export function isDialogOpen() {
  return stack.length > 0;
}

// ---------------------------------------------------------------------------
// Menus

/**
 * Show a menu and resolve to the picked item's `value`, or null when it's
 * dismissed (Esc, a click outside, the window losing focus or resizing).
 * `details`: an element with more to read, under the title.
 * An item is { label, value } and may have: detail (more about it), keys ('Ctrl+Shift+T', what does the same), icon,
 * disabled, danger (it can't be taken back), separatorBefore, heading (a name for the items from here on).
 */
export function showMenu({ anchor = null, title = '', subtitle = '', details = null, items = [] } = {}) {
  return new Promise((resolve) => {
    const list = Array.isArray(items) ? items.filter(Boolean) : [];
    const menu = attrs(make('div', 'menu'), {
      role: 'menu',
      tabindex: '-1',
      'aria-label': title || null,
    });

    if (title || subtitle || details) {
      const head = make('div', 'menu-header');
      if (title) head.append(make('div', 'menu-title', title));
      if (subtitle) head.append(make('div', 'menu-subtitle', subtitle));
      if (details) head.append(details);
      menu.append(head);
    }

    const body = make('div', 'menu-items');
    const withIcons = list.some((item) => item.icon);
    if (withIcons) menu.classList.add('has-icons');
    const rows = list.map((item, index) => {
      if (item.separatorBefore && index > 0) {
        body.append(attrs(make('div', 'menu-separator'), { role: 'separator' }));
      }
      if (item.heading) body.append(make('div', 'menu-heading', item.heading));
      const row = attrs(make('div', item.danger ? 'menu-item danger' : 'menu-item'), { role: 'menuitem', tabindex: '-1' });
      const disabled = Boolean(item.disabled);
      if (disabled) {
        row.classList.add('disabled');
        row.setAttribute('aria-disabled', 'true');
      }
      row.append(attrs(make('span', 'menu-key', index < 9 ? String(index + 1) : ''), { 'aria-hidden': 'true' }));
      if (withIcons) row.append(menuIcon(item.icon));
      row.append(make('span', 'menu-label', item.label ?? ''));
      if (item.detail) row.append(make('span', 'menu-detail', item.detail));
      if (item.keys) row.append(keyCaps(item.keys));
      body.append(row);
      return { row, value: item.value, disabled };
    });
    if (rows.length === 0) body.append(make('div', 'menu-empty', 'Nothing to show'));
    menu.append(body);

    let active = -1;
    const activate = (index, scroll = true) => {
      if (active >= 0) rows[active].row.classList.remove('active');
      active = index;
      if (index < 0) {
        menu.focus({ preventScroll: true });
        return;
      }
      const { row } = rows[index];
      row.classList.add('active');
      row.focus({ preventScroll: true });
      if (scroll) row.scrollIntoView({ block: 'nearest' });
    };
    // The next enabled row from `from` in direction `dir`, wrapping; -1 if none.
    // from = -1 starts before the first row (or after the last when dir < 0).
    const next = (from, dir) => {
      const count = rows.length;
      const start = from < 0 ? (dir > 0 ? -1 : count) : from;
      for (let step = 1; step <= count; step += 1) {
        const index = (((start + dir * step) % count) + count) % count;
        if (!rows[index].disabled) return index;
      }
      return -1;
    };
    const pick = (index) => {
      const target = rows[index];
      if (target && !target.disabled) entry.close(target.value);
    };
    const rowIndex = (node) => {
      const row = node instanceof Element ? node.closest('.menu-item') : null;
      return row ? rows.findIndex((r) => r.row === row) : -1;
    };

    const onKey = (event) => {
      if (event.isComposing) return;
      const key = String(event.key ?? '');
      const plain = !event.ctrlKey && !event.altKey && !event.metaKey;
      if (key === 'Escape') entry.close(null);
      else if (key === 'ArrowDown') activate(next(active, 1));
      else if (key === 'ArrowUp') activate(next(active, -1));
      else if (key === 'Home' || key === 'PageUp') activate(next(-1, 1));
      else if (key === 'End' || key === 'PageDown') activate(next(-1, -1));
      else if (key === 'Tab') activate(next(active, event.shiftKey ? -1 : 1));
      else if (key === 'Enter' || key === ' ') pick(active);
      else if (plain && /^[1-9]$/.test(key)) pick(Number(key) - 1);
      else return;
      // preventDefault also cancels the keypress, so an Enter that picks an
      // item can't go on to press a button in whatever opens next.
      event.preventDefault();
      event.stopPropagation();
    };

    body.addEventListener('pointermove', (event) => {
      const index = rowIndex(event.target);
      if (index >= 0 && index !== active && !rows[index].disabled) activate(index, false);
    });
    body.addEventListener('click', (event) => {
      if (event.detail > 1) return; // the second half of a double click on what opened this menu
      const index = rowIndex(event.target);
      if (index >= 0) pick(index);
    });
    // Keep focus on the active row and don't start a text selection.
    menu.addEventListener('mousedown', (event) => event.preventDefault());
    menu.addEventListener('contextmenu', (event) => event.preventDefault());

    const entry = {
      kind: 'menu',
      el: menu,
      panel: menu,
      anchorEl: anchor instanceof Element ? anchor : null,
      done: resolve,
      close: (value) => finish(entry, value),
      onKey,
    };
    open(entry);
    placeMenu(menu, anchor);
    entry.viewport = viewportSize();
    activate(next(-1, 1));
  });
}

function menuIcon(icon) {
  const span = attrs(make('span', 'menu-icon'), { 'aria-hidden': 'true' });
  if (icon && icon.symbol) {
    span.textContent = String(icon.symbol);
    if (typeof icon.hex === 'string' && HEX_RE.test(icon.hex)) span.style.setProperty('--icon-color', icon.hex);
  }
  return span;
}

/**
 * Put the menu below its anchor (beside it for sidebar items, at the point for
 * {x, y}), flipping and clamping so it stays inside the window.
 */
function placeMenu(menu, anchor) {
  const viewW = document.documentElement.clientWidth || window.innerWidth;
  const viewH = document.documentElement.clientHeight || window.innerHeight;
  // Layout size: getBoundingClientRect would include the opening animation's scale.
  const width = menu.offsetWidth;
  const height = menu.offsetHeight;
  let x = 0;
  let y = 0;
  if (anchor instanceof Element) {
    const item = anchor.closest('.workspace-item, .session-item');
    if (item) {
      const r = item.getBoundingClientRect();
      x = r.right + 4;
      y = r.top - 5;
      if (x + width > viewW - EDGE) x = r.left - width - 4;
    } else {
      const r = anchor.getBoundingClientRect();
      x = r.left;
      y = r.bottom + 4;
      if (x + width > viewW - EDGE) x = r.right - width;
      if (y + height > viewH - EDGE && r.top - 4 - height >= EDGE) y = r.top - 4 - height;
    }
  } else if (anchor && Number.isFinite(anchor.x) && Number.isFinite(anchor.y)) {
    x = anchor.x + 2;
    y = anchor.y + 2;
    if (x + width > viewW - EDGE) x = anchor.x - width - 2;
    if (y + height > viewH - EDGE) y = anchor.y - height - 2;
  } else {
    x = (viewW - width) / 2;
    y = (viewH - height) / 3;
  }
  menu.style.left = `${Math.round(clamp(x, EDGE, viewW - EDGE - width))}px`;
  menu.style.top = `${Math.round(clamp(y, EDGE, viewH - EDGE - height))}px`;
}

// ---------------------------------------------------------------------------
// Confirm

/**
 * Ask a yes/no question. Resolves true when confirmed.
 * Enter presses the focused button (the confirm button, or Cancel when
 * `danger`, so a reflexive Enter can't do damage); Esc cancels.
 */
export function confirmDialog({
  title = '',
  message = '',
  confirmLabel = 'OK',
  cancelLabel = 'Cancel',
  danger = false,
} = {}) {
  return new Promise((resolve) => {
    const base = `td-dialog-${++nextId}`;
    const backdrop = make('div', 'backdrop');
    const dialog = attrs(make('div', danger ? 'dialog dialog-confirm danger' : 'dialog dialog-confirm'), {
      role: 'alertdialog',
      'aria-modal': 'true',
      'aria-labelledby': `${base}-title`,
      'aria-describedby': `${base}-message`,
      tabindex: '-1',
    });
    const header = make('div', 'dialog-header');
    header.append(attrs(make('h2', 'dialog-title', title), { id: `${base}-title` }));
    const body = make('div', 'dialog-body');
    body.append(attrs(make('p', 'dialog-message', message), { id: `${base}-message` }));
    const cancel = attrs(make('button', 'dialog-cancel', cancelLabel), { type: 'button' });
    const confirm = attrs(make('button', danger ? 'primary danger' : 'primary', confirmLabel), { type: 'button' });
    const actions = make('div', 'dialog-actions');
    actions.append(cancel, confirm);
    dialog.append(header, body, actions);
    backdrop.append(dialog);

    cancel.addEventListener('click', () => entry.close(false));
    confirm.addEventListener('click', () => entry.close(true));
    // A click on the backdrop cancels, but not the end of a drag that started
    // inside the dialog.
    let downOnBackdrop = false;
    backdrop.addEventListener('mousedown', (event) => {
      downOnBackdrop = event.target === backdrop;
      if (downOnBackdrop) event.preventDefault();
    });
    backdrop.addEventListener('click', (event) => {
      if (downOnBackdrop && event.target === backdrop) entry.close(false);
      downOnBackdrop = false;
    });

    const entry = {
      kind: 'dialog',
      el: backdrop,
      panel: dialog,
      done: resolve,
      close: (value) => finish(entry, value),
      onKey(event) {
        if (event.isComposing) return;
        const key = String(event.key ?? '');
        if (key === 'Escape') entry.close(false);
        else if (key === 'Enter') entry.close(document.activeElement !== cancel);
        else if (key === 'Tab') trapTab(event, dialog);
        else if (key === 'ArrowLeft' || key === 'ArrowRight') {
          (document.activeElement === cancel ? confirm : cancel).focus();
        } else return;
        event.preventDefault();
        event.stopPropagation();
      },
    };
    open(entry);
    (danger ? cancel : confirm).focus();
  });
}

// ---------------------------------------------------------------------------
// Overlay stack, focus and global listeners

function overlayRoot() {
  return document.getElementById('overlay-root') ?? document.body;
}

function topEntry() {
  return stack.length ? stack[stack.length - 1] : null;
}

function open(entry) {
  let restore = document.activeElement;
  const below = topEntry();
  if (below && below.kind === 'menu') {
    // Only one menu at a time: the new overlay replaces it and later gives
    // focus back to whatever had it before the menu.
    restore = below.restore;
    finish(below, null, false);
  }
  entry.restore = restore instanceof HTMLElement && restore !== document.body ? restore : null;
  entry.lastFocus = null;
  stack.push(entry);
  overlayRoot().append(entry.el);
}

function finish(entry, value, giveFocusBack = true) {
  const index = stack.indexOf(entry);
  if (index === -1) return; // already closed
  const wasTop = index === stack.length - 1;
  stack.splice(index, 1);
  entry.el.remove();
  if (giveFocusBack && wasTop) focusBack(entry.restore);
  entry.done(value);
}

function focusBack(target) {
  const below = topEntry();
  if (target && target.isConnected && (!below || below.el.contains(target))) {
    target.focus({ preventScroll: true });
  } else if (below) {
    focusInside(below);
  }
}

function focusInside(entry) {
  const last = entry.lastFocus;
  const usable = last && last.isConnected && entry.el.contains(last) && !last.disabled;
  (usable ? last : entry.panel).focus({ preventScroll: true });
}

function closeTopMenu() {
  const entry = topEntry();
  if (entry && entry.kind === 'menu') entry.close(null);
}

function viewportSize() {
  return `${document.documentElement.clientWidth}x${document.documentElement.clientHeight}`;
}

/** The key that went down last, and what was on top then. */
let pressed = { code: '', entry: null };

// A key that opened or closed an overlay has done its work, also when it's held a moment too long. Its
// repeats would pick something in the menu that just opened, or answer the program that has the keyboard again.
window.addEventListener(
  'keydown',
  (event) => {
    if (!event.repeat) {
      pressed = { code: event.code, entry: topEntry() };
    } else if (event.code === pressed.code && topEntry() !== pressed.entry) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
  },
  true,
);

/** The same for the key that is down now, when it closed something of another module (the find bar). */
export function spendKey() {
  pressed.entry = false;
}

document.addEventListener(
  'keydown',
  (event) => {
    const entry = topEntry();
    if (!entry) return;
    // app.js turns its shortcuts off while an overlay is open, so keep the
    // page from reloading here, and from being printed (Ctrl+Shift+P again).
    const key = String(event.key ?? '');
    if (key === 'F5' || ((event.ctrlKey || event.metaKey) && /^[rp]$/i.test(key))) {
      event.preventDefault();
      event.stopPropagation();
      return;
    }
    entry.onKey(event);
  },
  true,
);

// Focus trap: focus that lands outside the top overlay goes back inside.
document.addEventListener('focusin', (event) => {
  const entry = topEntry();
  if (!entry) return;
  if (entry.el.contains(event.target)) entry.lastFocus = event.target;
  else focusInside(entry);
});

// A press outside a menu closes it. A press on the menu's own anchor closes
// it without reopening it (the click that follows is swallowed), unless it
// lands on a different button inside the anchor, like a row's ⋯ button.
document.addEventListener(
  'pointerdown',
  (event) => {
    const entry = topEntry();
    if (!entry || entry.kind !== 'menu' || entry.el.contains(event.target)) return;
    const anchor = entry.anchorEl;
    if (anchor && event.target instanceof Element && anchor.contains(event.target)) {
      const control = event.target.closest('button, a, input, [role="button"]');
      if (!control || control === anchor || !anchor.contains(control)) {
        swallowClick = { el: anchor, until: performance.now() + 800 };
      }
    }
    entry.close(null);
  },
  true,
);

document.addEventListener(
  'wheel',
  (event) => {
    const entry = topEntry();
    if (entry && entry.kind === 'menu' && !entry.el.contains(event.target)) entry.close(null);
  },
  { capture: true, passive: true },
);

window.addEventListener('blur', closeTopMenu);
// Only a real size change moves things out from under the menu.
window.addEventListener('resize', () => {
  const entry = topEntry();
  if (entry && entry.kind === 'menu' && entry.viewport !== viewportSize()) entry.close(null);
});

window.addEventListener(
  'click',
  (event) => {
    const swallow = swallowClick;
    swallowClick = null;
    if (swallow && performance.now() < swallow.until && swallow.el.contains(event.target)) {
      event.preventDefault();
      event.stopPropagation();
    }
  },
  true,
);

/** Tab and Shift+Tab cycle through the container's focusable elements. */
function trapTab(event, container) {
  const items = focusables(container);
  if (items.length === 0) {
    container.focus({ preventScroll: true });
    return;
  }
  const current = document.activeElement;
  const index = items.indexOf(current);
  let target;
  if (index >= 0) {
    target = items[(index + (event.shiftKey ? -1 : 1) + items.length) % items.length];
  } else if (current && current !== container && container.contains(current)) {
    // Focus is on something outside the tab order (say a grid button that
    // isn't the tab stop): go to the nearest one in document order.
    target = event.shiftKey
      ? [...items].reverse().find((el) => current.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_PRECEDING)
      : items.find((el) => current.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING);
    target = target ?? (event.shiftKey ? items[items.length - 1] : items[0]);
  } else {
    target = event.shiftKey ? items[items.length - 1] : items[0];
  }
  target.focus();
}

function focusables(container) {
  return [...container.querySelectorAll('button, input, select, textarea, summary, a[href], [tabindex]')].filter(
    // What is in a closed <details> has a size, but isn't visible.
    (el) => !el.disabled && el.tabIndex >= 0 && el.getClientRects().length > 0 && el.checkVisibility(),
  );
}

// ---------------------------------------------------------------------------
// Small helpers

function attrs(node, values) {
  for (const [key, value] of Object.entries(values)) {
    if (value == null || value === false) continue;
    node.setAttribute(key, value === true ? '' : String(value));
  }
  return node;
}

function textInput(id, { className = '', mono = false, maxLength = 0, placeholder = '', title = '' } = {}) {
  const input = attrs(make('input', ['text-input', mono ? 'mono' : '', className].filter(Boolean).join(' ')), {
    id,
    type: 'text',
    spellcheck: 'false',
    autocomplete: 'off',
    autocapitalize: 'off',
    autocorrect: 'off',
    placeholder: placeholder || null,
    title: title || null,
  });
  if (maxLength > 0) input.maxLength = maxLength;
  return input;
}

function hint(id, input) {
  const node = attrs(make('div', 'field-hint'), { id });
  node.hidden = true;
  input.setAttribute('aria-describedby', id);
  return node;
}

/** Show `error` (red) or else `normal` (dim, or `normalClass`), or nothing. */
function showHint(node, input, error, normal, normalClass = '') {
  const text = error ?? normal;
  node.textContent = text ?? '';
  node.hidden = !text;
  node.classList.toggle('error', Boolean(error));
  node.classList.toggle('warn', !error && Boolean(text) && normalClass === 'warn');
  if (error) input.setAttribute('aria-invalid', 'true');
  else input.removeAttribute('aria-invalid');
}

/** A labelled field around one control. */
function field(labelText, forId, ...children) {
  const box = make('div', 'field');
  box.append(attrs(make('label', 'field-label', labelText), { for: forId }), ...children);
  return box;
}

// For the dialogs in other modules, which share this stack, its focus rules and its look.
export { attrs, field, finish as closeOverlay, hint, make, open as openOverlay, showHint, textInput, trapTab };
