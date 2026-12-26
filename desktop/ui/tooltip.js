// Tooltips drawn by the window instead of the browser, for every `title` in it.
//
// Why: a native tooltip hides and starts over whenever its element's title changes, and tab and
// pane titles change several times a second while a program animates its terminal title (Claude
// Code's spinner), so hovering a busy tab made its tooltip blink. Here one element shows the
// hovered item's text and updates it in place, and it can be styled like the rest of the window.
//
// Any element with a `title` gets one: the title moves to `data-tip` as soon as it's set (so the
// browser never shows its own), and `setTip(node, text)` sets `data-tip` directly. In the text,
// `\n` starts a line (the first is the main one, the rest are dimmer), and a line ending in a key
// combo like "(Ctrl+Shift+T)" shows the combo as a key hint.

const SHOW_MS = 500; // hover this long before a tooltip shows...
const WARM_MS = 400; // ...unless one hid this recently: then at once (moving along the tabs)
const GAP = 6; // px between the item and its tooltip
const MARGIN = 6; // px kept free at the window's edges
const TIP = '[data-tip]:not([data-tip=""])';
const KEY = String.raw`(?:Esc|Enter|Tab|Space|Backspace|Del|Delete|Home|End|PageUp|PageDown|F\d{1,2}|[←→↑↓]|[A-Z0-9,.=+/-])`;
const COMBO = new RegExp(String.raw`^(.*\S)\s+\(((?:(?:Ctrl|Shift|Alt)\+)*${KEY})\)$`);

const tip = {
  root: null, // the tooltip element
  anchor: null, // the item it belongs to: shown, or waiting to show
  shown: false,
  text: null, // what it shows
  timer: 0,
  hiddenAt: 0, // when the last one hid (for WARM_MS)
  pointer: { x: 0, y: 0 },
  left: 0, // where it was put, kept while its text changes so it doesn't jitter
  // Where the item last clicked is: no tooltip there until the pointer leaves it. A rectangle, not
  // the element, because a click can rebuild what it hit (clicking a tab rebuilds the tab bar).
  blocked: null,
};

/** Sets an element's tooltip ('' for none). Showing tooltips update in place. */
export function setTip(node, text) {
  if (!node) return;
  if (node.hasAttribute('title')) node.removeAttribute('title');
  const value = String(text ?? '');
  if (node.getAttribute('data-tip') !== value) {
    node.setAttribute('data-tip', value);
    describe(node, value);
  }
}

/** Starts the tooltips. Call once, before the page builds its content. */
export function initTooltips() {
  if (tip.root) return;
  tip.root = document.createElement('div');
  tip.root.id = 'tooltip';
  tip.root.className = 'tooltip';
  tip.root.setAttribute('role', 'tooltip');
  tip.root.hidden = true;
  document.body.append(tip.root);

  for (const node of document.querySelectorAll('[title]')) adopt(node);
  new MutationObserver(onMutations).observe(document.body, {
    subtree: true,
    childList: true,
    attributes: true,
    attributeFilter: ['title', 'data-tip'],
  });

  document.addEventListener('pointerover', onPointerOver, true);
  document.addEventListener('pointermove', onPointerMove, { capture: true, passive: true });
  document.addEventListener('pointerout', (event) => {
    if (!event.relatedTarget) hide(); // left the window
  });
  document.addEventListener('pointerdown', block, true);
  document.addEventListener('dragstart', block, true);
  document.addEventListener('keydown', () => hide(), true);
  document.addEventListener('wheel', () => hide(), { capture: true, passive: true });
  window.addEventListener('blur', () => hide());
  window.addEventListener('resize', () => hide());
}

// ---------------------------------------------------------------------------
// title -> data-tip

/** Moves a `title` to `data-tip`. Options in a native <select> list keep theirs: it draws over the page. */
function adopt(node) {
  const title = node.getAttribute?.('title');
  if (title === null || title === undefined || node instanceof HTMLOptionElement) return;
  node.removeAttribute('title');
  if (node.getAttribute('data-tip') !== title) {
    node.setAttribute('data-tip', title);
    describe(node, title);
  }
}

/** The title also described the element to screen readers; keep that. */
function describe(node, text) {
  if (text) node.setAttribute('aria-description', text);
  else node.removeAttribute('aria-description');
}

function onMutations(mutations) {
  let recheck = false;
  for (const mutation of mutations) {
    const target = mutation.target;
    if (target === tip.root || tip.root.contains(target)) continue;
    if (mutation.type === 'attributes') {
      if (mutation.attributeName === 'title') adopt(target);
      // The hovered item's text changed, or something inside it got or lost a tooltip.
      else if (tip.anchor?.contains(target)) recheck = true;
      continue;
    }
    // Terminal output can rebuild xterm.js rows many times a second: nothing to adopt there.
    if (target instanceof Element && target.closest('.xterm')) continue;
    for (const node of mutation.addedNodes) {
      if (!(node instanceof Element)) continue;
      adopt(node);
      for (const inner of node.querySelectorAll('[title]')) adopt(inner);
    }
    if (tip.anchor && !tip.anchor.isConnected) recheck = true;
  }
  if (recheck) recheckAnchor();
}

/**
 * The item's tooltip changed, or the item was rebuilt (tabs are, now and then): carry on with
 * whatever has a tooltip under the pointer now, without hiding in between.
 */
function recheckAnchor() {
  const next = tipAt(tip.pointer.x, tip.pointer.y);
  if (!next || isBlocked()) {
    hide();
    return;
  }
  tip.anchor = next;
  if (tip.shown) render();
}

function tipAt(x, y) {
  const node = document.elementFromPoint(x, y);
  return node instanceof Element ? node.closest(TIP) : null;
}

// ---------------------------------------------------------------------------
// Showing and hiding

function onPointerOver(event) {
  track(event);
  if (event.pointerType === 'touch') return;
  point(event.target instanceof Element ? event.target.closest(TIP) : null);
}

/** After a key or a click put the tooltip away, moving the pointer brings it back (as natively). */
function onPointerMove(event) {
  track(event);
  if (event.pointerType === 'touch' || tip.anchor || !(event.target instanceof Element)) return;
  const target = event.target.closest(TIP);
  if (target && !isBlocked()) point(target);
}

function track(event) {
  tip.pointer = { x: event.clientX, y: event.clientY };
  isBlocked(); // forgets the clicked item once the pointer leaves it
}

/** The pointer is over `target` (an item with a tooltip, or null). */
function point(target) {
  if (target === tip.anchor) return;
  const warm = tip.shown || Date.now() - tip.hiddenAt < WARM_MS;
  hide();
  if (!target || isBlocked()) return;
  tip.anchor = target;
  if (warm) show(false);
  else tip.timer = setTimeout(() => show(true), SHOW_MS);
}

/** A click (or a drag) on an item puts its tooltip away until the pointer leaves it, as natively. */
function block(event) {
  const target = event.target instanceof Element ? event.target.closest(TIP) : null;
  tip.blocked = target ? target.getBoundingClientRect() : null;
  hide();
  tip.hiddenAt = 0; // the next one waits again
}

/** The pointer is still where the last click was; once it leaves, that's forgotten. */
function isBlocked() {
  const area = tip.blocked;
  if (!area) return false;
  const { x, y } = tip.pointer;
  if (x >= area.left && x <= area.right && y >= area.top && y <= area.bottom) return true;
  tip.blocked = null;
  return false;
}

function show(animate) {
  tip.timer = 0;
  if (!tip.anchor?.isConnected || !tip.anchor.getAttribute('data-tip')) {
    hide();
    return;
  }
  tip.shown = true;
  tip.text = null;
  tip.root.classList.toggle('tooltip-enter', animate);
  tip.root.hidden = false;
  render(true);
}

function hide() {
  clearTimeout(tip.timer);
  tip.timer = 0;
  tip.anchor = null;
  if (!tip.shown) return;
  tip.shown = false;
  tip.hiddenAt = Date.now();
  tip.root.hidden = true;
}

/** Draws the anchor's text (if it changed) and places the tooltip next to the anchor. */
function render(fresh = false) {
  const text = tip.anchor.getAttribute('data-tip') ?? '';
  if (text !== tip.text) {
    tip.text = text;
    tip.root.replaceChildren(...text.split('\n').map(lineNode));
  }
  place(fresh);
}

function lineNode(line, index) {
  const row = document.createElement('div');
  row.className = index === 0 ? 'tooltip-line' : 'tooltip-line tooltip-more';
  const combo = COMBO.exec(line);
  if (combo) {
    const keys = document.createElement('span');
    keys.className = 'tooltip-keys';
    keys.textContent = combo[2];
    row.append(breakable(combo[1]), keys);
  } else {
    row.textContent = breakable(line);
  }
  return row;
}

/** Long paths wrap after a \ or / (a zero-width space there) rather than anywhere. */
function breakable(text) {
  return text.replace(/[\\/](?=[^\\/\s])/g, '$&\u200b');
}

/**
 * Below the item (above it when there's no room), centered on the pointer. A tooltip that's
 * already showing keeps its left edge while its text changes, so it doesn't jitter.
 */
function place(fresh) {
  const root = tip.root;
  const rect = tip.anchor.getBoundingClientRect();
  const width = root.offsetWidth;
  const height = root.offsetHeight;
  const maxLeft = Math.max(MARGIN, window.innerWidth - width - MARGIN);
  if (fresh) {
    const { x } = tip.pointer;
    const center = x >= rect.left && x <= rect.right ? x : rect.left + rect.width / 2;
    tip.left = center - width / 2;
  }
  tip.left = Math.min(Math.max(tip.left, MARGIN), maxLeft);
  let top = rect.bottom + GAP;
  if (top + height > window.innerHeight - MARGIN && rect.top - GAP - height >= MARGIN) {
    top = rect.top - GAP - height;
  }
  root.style.left = `${Math.round(tip.left)}px`;
  root.style.top = `${Math.round(top)}px`;
}
