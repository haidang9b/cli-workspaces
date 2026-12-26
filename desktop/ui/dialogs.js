// Menus, confirmations, the workspace and folder forms, and settings. See
// README.md for the API.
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
import { createCommandList } from './commands.js';
import { icon } from './icons.js';
import { plural, sizeText } from './reviewparts.js';

const EDGE = 8; // keep menus this far from the window edges
const NAME_RE = /^[A-Za-z0-9_-]{1,64}$/;
const HEX_RE = /^#[0-9a-fA-F]{6}$/;
const MAX_ICON_CHARS = 8; // same limit as the backend (config::MAX_ICON_CHARS)
const NAME_HINT = 'Letters, digits, - and _';
const MAX_FOLDER_CHARS = 40; // same limit as the backend (config::MAX_FOLDER_CHARS)
const TOP_LEVEL = 'None (top level)';
const FALLBACK_ERROR = 'Something went wrong.';
const COMMANDS_HINT = "Pick them in the workspace's menu, or in a pane of the layout below. Saving starts nothing.";
const LAYOUT_HINT = 'Opening this workspace starts these panes. With 1 pane and Shell, it just opens a shell.';
const MAX_PANES = 9; // sanity cap on a layout's pane count from the backend
/** The backend's layout presets, used when overview.layouts is missing. */
const DEFAULT_LAYOUTS = [
  { id: 'single', name: '1 pane', panes: 1 },
  { id: 'columns', name: '2 side by side', panes: 2 },
  { id: 'rows', name: '2 stacked', panes: 2 },
  { id: 'main-side', name: '3: 1 big + 2', panes: 3 },
  { id: 'grid', name: '4: 2 × 2', panes: 4 },
];
/** Layouts style.css draws ([data-shape]), with their pane counts. Others get a row of boxes. */
const LAYOUT_SHAPES = new Map([
  ['single', 1],
  ['columns', 2],
  ['rows', 2],
  ['main-side', 3],
  ['grid', 4],
]);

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
// Workspace form

/**
 * Create or edit a workspace. Resolves true once `save` succeeded, false when
 * cancelled. `save` is the authority on what's valid: when it rejects, its
 * message is shown and the dialog stays open. `checkCommands`: api.checkCommands.
 */
export function workspaceDialog({
  overview = null,
  existing = null,
  defaultDir = '',
  defaultName = '',
  defaultFolder = null,
  pickFolder = null,
  checkCommands,
  save,
} = {}) {
  return new Promise((resolve) => {
    const icons = (Array.isArray(overview?.icons) ? overview.icons : []).filter((icon) => icon && icon.name);
    const colors = (Array.isArray(overview?.colors) ? overview.colors : []).filter((color) => color && color.name);
    const layouts = layoutList(overview);
    const launches = launchChoices(overview);
    const base = `td-ws-${++nextId}`;
    const editing = Boolean(existing);

    let closed = false;
    let saving = false;
    let picking = false;
    let iconName = null; // selected built-in icon, by name
    let colorName = null; // selected named color
    let layoutId = layouts.some((layout) => layout.id === existing?.layout)
      ? existing.layout
      : (layouts.find((layout) => layout.id === 'single') ?? layouts[0]).id;
    let focusPane = -1; // pane row with focus or the pointer: its box is lit in the diagram
    let hoverPane = -1;
    const touched = { name: false, dir: false, color: false };

    // --- DOM -------------------------------------------------------------
    const backdrop = make('div', 'backdrop');
    const form = attrs(make('form', 'dialog dialog-workspace'), {
      role: 'dialog',
      'aria-modal': 'true',
      'aria-labelledby': `${base}-title`,
      tabindex: '-1',
      novalidate: true,
      autocomplete: 'off',
    });
    const header = make('div', 'dialog-header');
    header.append(
      attrs(make('h2', 'dialog-title', editing ? 'Edit workspace' : 'New workspace'), { id: `${base}-title` }),
    );
    const body = make('div', 'dialog-body');

    // Name
    const nameInput = textInput(`${base}-name`, { maxLength: 64, placeholder: 'e.g. api' });
    const nameHint = hint(`${base}-name-hint`, nameInput);
    body.append(field('Name', nameInput.id, nameInput, nameHint));

    // Where it shows in the sidebar: a folder, or the top level.
    const folderSelect = folderChoice(`${base}-folder`, overview, existing ? existing.folder : defaultFolder);
    body.append(field('In folder', folderSelect.id, folderSelect));

    // The folder on disk
    const dirInput = textInput(`${base}-dir`, { mono: true, placeholder: 'Full path of the folder' });
    const browseButton = attrs(make('button', 'browse', 'Browse…'), { type: 'button', title: 'Choose a folder' });
    browseButton.hidden = typeof pickFolder !== 'function';
    const dirRow = make('div', 'field-row');
    dirRow.append(dirInput, browseButton);
    const dirHint = hint(`${base}-dir-hint`, dirInput);
    body.append(field('Path', dirInput.id, dirRow, dirHint));

    // Preview, like the sidebar shows it. Above what changes it, so it's in view while picking.
    const previewIcon = make('span', 'preview-icon');
    const previewName = make('span', 'preview-name');
    const preview = attrs(make('div', 'ws-preview'), { 'aria-labelledby': `${base}-preview-label` });
    preview.append(previewIcon, previewName);
    body.append(group('Preview', `${base}-preview-label`, preview));

    // Icon: None + built-ins (drawn in the chosen color) + custom text.
    const iconGrid = attrs(make('div', 'icon-grid'), { role: 'group', 'aria-labelledby': `${base}-icon-label` });
    const iconChoices = [{ name: null, button: choiceButton('icon-choice choice-none', 'None', 'No icon') }];
    for (const icon of icons) {
      iconChoices.push({ name: String(icon.name), button: choiceButton('icon-choice', icon.value, icon.name) });
    }
    iconGrid.append(...iconChoices.map((choice) => choice.button));
    const iconCustom = textInput(`${base}-icon-custom`, {
      className: 'custom-icon',
      maxLength: 32,
      placeholder: 'e.g. AP',
      title: `Up to ${MAX_ICON_CHARS} characters: letters or an emoji`,
    });
    const iconHint = hint(`${base}-icon-hint`, iconCustom);
    body.append(group('Icon', `${base}-icon-label`, iconGrid, customRow(iconCustom, iconHint)));

    // Color: None + named swatches + custom #RRGGBB with a native picker.
    const swatches = attrs(make('div', 'swatches'), { role: 'group', 'aria-labelledby': `${base}-color-label` });
    const colorChoices = [{ name: null, hex: null, button: choiceButton('swatch choice-none', 'None', 'No color') }];
    for (const color of colors) {
      const hex = normalizeHex(color.value);
      const button = choiceButton('swatch', '', color.name);
      if (hex) button.style.setProperty('--swatch', hex);
      colorChoices.push({ name: String(color.name), hex, button });
    }
    swatches.append(...colorChoices.map((choice) => choice.button));
    const colorCustom = textInput(`${base}-color-custom`, {
      className: 'custom-color',
      mono: true,
      maxLength: 7,
      placeholder: '#RRGGBB',
    });
    const colorPicker = attrs(make('input', 'color-picker'), {
      type: 'color',
      title: 'Pick a color',
      'aria-label': 'Pick a custom color',
    });
    const colorHint = hint(`${base}-color-hint`, colorCustom);
    body.append(group('Color', `${base}-color-label`, swatches, customRow(colorCustom, colorPicker, colorHint)));

    // The saved commands, before the layout, whose panes can run them.
    const commandList = createCommandList({
      saved: existing?.commands ?? [],
      check: checkCommands,
      panesRunning: (id) => paneRows.flatMap((pane, index) => (!pane.row.hidden && pane.launch().id === id ? [index + 1] : [])),
      changed: () => {
        offerCommands();
        changed();
      },
    });
    const commandsField = group(
      'Commands',
      `${base}-commands-label`,
      ...commandList.nodes,
      make('div', 'field-hint', COMMANDS_HINT),
    );
    commandsField.classList.add('commands-field');
    body.append(commandsField);

    // Layout: a preset (radio group of small diagrams) and what each pane runs.
    const layoutGroup = attrs(make('div', 'layout-choices'), {
      role: 'radiogroup',
      'aria-labelledby': `${base}-layout-label`,
    });
    const layoutChoices = layouts.map((layout) => {
      const button = attrs(make('button', 'layout-choice'), {
        type: 'button',
        role: 'radio',
        'aria-checked': 'false',
        title: layout.name,
        tabindex: '-1',
      });
      const { diagram, boxes } = layoutDiagram(layout);
      button.append(diagram, make('span', 'layout-name', layout.name));
      return { id: layout.id, panes: layout.panes, button, boxes };
    });
    layoutGroup.append(...layoutChoices.map((choice) => choice.button));
    // One row per pane of the largest layout; rows past the chosen layout's
    // count are hidden but keep their choice while the dialog is open, so
    // arrowing through the presets doesn't lose anything. New rows start as Shell.
    const savedPanes = Array.isArray(existing?.panes) ? existing.panes : [];
    const paneList = make('div', 'layout-panes');
    const paneRows = [];
    for (let index = 0; index < Math.max(...layouts.map((layout) => layout.panes)); index += 1) {
      const id = `${base}-pane-${index + 1}`;
      const { select, launch, offer } = paneSelect(id, launches, savedPanes[index]);
      const row = make('div', 'layout-pane');
      row.append(attrs(make('label', 'layout-pane-label', `Pane ${index + 1}`), { for: id }), select);
      paneList.append(row);
      paneRows.push({ row, select, launch, offer });
    }
    const offerCommands = () => {
      const commands = commandList.commands();
      for (const pane of paneRows) pane.offer(commands);
    };
    offerCommands();
    const layoutHint = make('div', 'field-hint', LAYOUT_HINT);
    const layoutField = group('Layout', `${base}-layout-label`, layoutGroup, paneList, layoutHint);
    layoutField.classList.add('layout-field');
    body.append(layoutField);

    // The backend's answer when it refuses to save.
    const errorBox = attrs(make('div', 'dialog-error'), { role: 'alert' });
    errorBox.hidden = true;
    body.append(errorBox);

    const cancelButton = attrs(make('button', 'dialog-cancel', 'Cancel'), { type: 'button' });
    const saveButton = attrs(make('button', 'primary', 'Save'), { type: 'submit' });
    const actions = make('div', 'dialog-actions');
    actions.append(cancelButton, saveButton);
    form.append(header, body, actions);
    backdrop.append(form);

    // --- Initial values ----------------------------------------------------
    const builtInFor = (text) => {
      const wanted = String(text).trim().toLowerCase();
      return icons.find((icon) => String(icon.name).toLowerCase() === wanted) ?? null;
    };
    nameInput.value = existing?.name ?? (defaultName || '');
    dirInput.value = existing?.dir ?? defaultDir ?? '';
    if (existing?.icon) {
      const builtIn = builtInFor(existing.icon);
      if (builtIn) iconName = String(builtIn.name);
      else iconCustom.value = String(existing.icon);
    }
    if (existing?.color) {
      const text = String(existing.color).trim();
      const named = colorChoices.find((choice) => choice.name !== null && choice.name.toLowerCase() === text.toLowerCase());
      if (named) colorName = named.name;
      else colorCustom.value = text;
    }

    // --- Derived values ----------------------------------------------------
    const iconText = () => iconCustom.value.trim();
    const iconSymbol = () => {
      if (iconName !== null) return String(builtInFor(iconName)?.value ?? '');
      const text = iconText();
      return text ? String(builtInFor(text)?.value ?? text) : '';
    };
    const currentHex = () =>
      colorName !== null
        ? (colorChoices.find((choice) => choice.name === colorName)?.hex ?? null)
        : normalizeHex(colorCustom.value);
    const currentLayout = () => layoutChoices.find((choice) => choice.id === layoutId) ?? layoutChoices[0];
    /** One launch per pane of the chosen layout, as fresh objects. */
    const currentPanes = () =>
      paneRows
        .slice(0, currentLayout().panes)
        .map((pane) => normalizeLaunch(pane.launch()));

    const nameError = () => {
      const name = nameInput.value.trim();
      if (!name) return touched.name ? 'Enter a name.' : null;
      if (name.length > 64) return 'At most 64 characters.';
      if (!NAME_RE.test(name)) {
        return /\s/.test(name) ? 'No spaces: use letters, digits, - and _.' : 'Use only letters, digits, - and _.';
      }
      return null;
    };
    const dirError = () => (touched.dir && !dirInput.value.trim() ? 'Choose a folder.' : null);
    const iconError = () => {
      const text = iconText();
      if (!text) return null;
      if ([...text].length > MAX_ICON_CHARS) return `At most ${MAX_ICON_CHARS} characters.`;
      // eslint-disable-next-line no-control-regex
      if (/[\u0000-\u001f\u007f-\u009f;"]/.test(text)) return 'Can\'t contain ; or ".';
      return null;
    };
    const colorError = () => {
      const text = colorCustom.value.trim();
      return text && !normalizeHex(text) ? 'Use #RRGGBB, for example #a855f7.' : null;
    };

    colorPicker.value = currentHex() ?? '#2dd4bf';

    // --- Rendering -----------------------------------------------------------
    const update = () => {
      const customIcon = iconText();
      for (const choice of iconChoices) {
        const pressed = choice.name === null ? iconName === null && !customIcon : choice.name === iconName;
        choice.button.setAttribute('aria-pressed', String(pressed));
      }
      const customColor = colorCustom.value.trim();
      for (const choice of colorChoices) {
        const pressed = choice.name === null ? colorName === null && !customColor : choice.name === colorName;
        choice.button.setAttribute('aria-pressed', String(pressed));
      }
      syncTabStop(iconGrid, iconChoices);
      syncTabStop(swatches, colorChoices);

      // Layout: the chosen preset is the group's one tab stop; its boxes are
      // numbered, and the box of the pane row in use is lit.
      const layout = currentLayout();
      const lit = focusPane >= 0 ? focusPane : hoverPane;
      for (const choice of layoutChoices) {
        const checked = choice === layout;
        choice.button.setAttribute('aria-checked', String(checked));
        choice.button.tabIndex = checked ? 0 : -1;
        choice.boxes.forEach((box, index) => box.classList.toggle('lit', checked && index === lit));
      }
      paneRows.forEach((pane, index) => {
        pane.row.hidden = index >= layout.panes;
      });
      commandList.refresh();

      const hex = currentHex();
      if (hex) form.style.setProperty('--ws-color', hex);
      else form.style.removeProperty('--ws-color');
      previewIcon.textContent = iconSymbol();
      const name = nameInput.value.trim();
      previewName.textContent = name || 'name';
      previewName.classList.toggle('placeholder', !name);

      showHint(nameHint, nameInput, nameError(), NAME_HINT);
      const missing =
        editing && existing.exists === false && dirInput.value.trim() === String(existing.dir ?? '').trim()
          ? "This folder doesn't exist anymore."
          : null;
      showHint(dirHint, dirInput, dirError(), missing, 'warn');
      showHint(iconHint, iconCustom, iconError(), null);
      // Don't complain about a half-typed color until it's complete or left.
      const colorShown = touched.color || customColor.length >= 7 ? colorError() : null;
      showHint(colorHint, colorCustom, colorShown, null);

      saveButton.disabled =
        saving || !name || !dirInput.value.trim() || Boolean(nameError() || iconError() || colorError());
      cancelButton.disabled = saving;
      browseButton.disabled = saving;
    };

    const showError = (text) => {
      errorBox.textContent = text || FALLBACK_ERROR;
      errorBox.hidden = false;
    };
    const hideError = () => {
      errorBox.hidden = true;
      errorBox.textContent = '';
    };
    const changed = () => {
      hideError();
      update();
    };

    // --- Actions -------------------------------------------------------------
    const browse = async () => {
      if (picking || saving || closed || typeof pickFolder !== 'function') return;
      picking = true;
      try {
        const picked = await pickFolder(dirInput.value.trim() || defaultDir || null);
        if (closed) return;
        if (typeof picked === 'string' && picked.trim()) {
          dirInput.value = picked;
          if (!nameInput.value.trim()) nameInput.value = suggestName(picked);
          hideError();
        }
      } catch (error) {
        if (!closed) showError(errorText(error));
      } finally {
        picking = false;
        if (!closed) update();
      }
    };

    const trySave = async () => {
      if (saving || closed) return;
      touched.name = true;
      touched.dir = true;
      touched.color = true;
      hideError();
      update();
      const problem = [
        [nameError(), nameInput],
        [dirError(), dirInput],
        [iconError(), iconCustom],
        [colorError(), colorCustom],
      ].find(([error]) => error);
      if (problem) {
        problem[1].focus();
        problem[1].select();
        return;
      }

      const payload = {
        original: existing?.name ?? null,
        name: nameInput.value.trim(),
        dir: dirInput.value.trim(),
        folder: folderSelect.value || null,
        icon: iconName ?? (iconText() || null),
        color: colorName ?? normalizeHex(colorCustom.value),
        layout: currentLayout().id,
        panes: currentPanes(),
        ...commandList.changes(),
      };
      const hadFocus = document.activeElement;
      saving = true;
      form.setAttribute('aria-busy', 'true');
      update();
      let failure = null;
      let refused = null;
      try {
        if (typeof save !== 'function') throw new Error('Saving is not available.');
        refused = await commandList.refused();
        if (!refused) await save(payload);
      } catch (error) {
        failure = errorText(error);
      }
      saving = false;
      if (closed) return;
      form.removeAttribute('aria-busy');
      if (refused) {
        update();
        refused.focus(); // what is wrong is said below it
        return;
      }
      if (failure === null) {
        entry.close(true);
        return;
      }
      showError(failure);
      update();
      // Disabling the focused Save button dropped focus; put it back.
      const focused = document.activeElement;
      if (!focused || focused === document.body || !form.contains(focused)) {
        const back = hadFocus instanceof HTMLElement && form.contains(hadFocus) && !hadFocus.disabled ? hadFocus : nameInput;
        back.focus({ preventScroll: true });
      }
    };

    // --- Events --------------------------------------------------------------
    nameInput.addEventListener('input', changed);
    folderSelect.addEventListener('change', changed);
    dirInput.addEventListener('input', changed);
    iconCustom.addEventListener('input', () => {
      iconName = null;
      changed();
    });
    colorCustom.addEventListener('input', () => {
      colorName = null;
      const hex = normalizeHex(colorCustom.value);
      if (hex) colorPicker.value = hex;
      changed();
    });
    colorCustom.addEventListener('blur', () => {
      if (closed) return;
      const hex = normalizeHex(colorCustom.value);
      if (hex && colorCustom.value !== hex) colorCustom.value = hex;
      if (colorCustom.value.trim()) touched.color = true;
      update();
    });
    const pickedColor = () => {
      colorName = null;
      colorCustom.value = String(colorPicker.value).toLowerCase();
      changed();
    };
    colorPicker.addEventListener('input', pickedColor);
    colorPicker.addEventListener('change', pickedColor);
    for (const choice of iconChoices) {
      choice.button.addEventListener('click', () => {
        iconName = choice.name;
        iconCustom.value = '';
        changed();
      });
    }
    for (const choice of colorChoices) {
      choice.button.addEventListener('click', () => {
        colorName = choice.name;
        colorCustom.value = '';
        touched.color = false;
        if (choice.hex) colorPicker.value = choice.hex;
        changed();
      });
    }
    gridKeys(iconGrid, iconChoices.map((choice) => choice.button));
    gridKeys(swatches, colorChoices.map((choice) => choice.button));
    const pickLayout = (choice) => {
      if (layoutId === choice.id) return;
      layoutId = choice.id;
      changed();
    };
    for (const choice of layoutChoices) {
      choice.button.addEventListener('click', () => pickLayout(choice));
    }
    // A radio group: arrows move and select (wrapping), Home/End go to the ends.
    layoutGroup.addEventListener('keydown', (event) => {
      if (event.ctrlKey || event.altKey || event.metaKey) return;
      const index = layoutChoices.findIndex((choice) => choice.button === document.activeElement);
      if (index < 0) return;
      const count = layoutChoices.length;
      let target;
      if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') target = (index - 1 + count) % count;
      else if (event.key === 'ArrowRight' || event.key === 'ArrowDown') target = (index + 1) % count;
      else if (event.key === 'Home') target = 0;
      else if (event.key === 'End') target = count - 1;
      else return;
      event.preventDefault();
      pickLayout(layoutChoices[target]);
      layoutChoices[target].button.focus();
    });
    paneRows.forEach((pane, index) => {
      pane.select.addEventListener('change', changed);
      pane.select.addEventListener('focus', () => {
        focusPane = index;
        update();
      });
      pane.select.addEventListener('blur', () => {
        if (focusPane === index) focusPane = -1;
        if (!closed) update();
      });
      pane.row.addEventListener('pointerenter', () => {
        hoverPane = index;
        update();
      });
      pane.row.addEventListener('pointerleave', () => {
        if (hoverPane === index) hoverPane = -1;
        update();
      });
    });
    browseButton.addEventListener('click', browse);
    cancelButton.addEventListener('click', () => {
      if (!saving) entry.close(false);
    });
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      trySave();
    });
    // The form doesn't close on a click outside: that would lose what was typed.
    backdrop.addEventListener('mousedown', (event) => {
      if (event.target === backdrop) event.preventDefault();
    });

    const entry = {
      kind: 'dialog',
      el: backdrop,
      panel: form,
      done: (value) => {
        closed = true;
        resolve(value);
      },
      close: (value) => finish(entry, value),
      onKey(event) {
        if (event.isComposing || event.keyCode === 229) return;
        const key = String(event.key ?? '');
        if (key === 'Escape') {
          if (!saving) entry.close(false);
        } else if (key === 'Tab') {
          trapTab(event, form);
        } else if (key === 'Enter' && !event.altKey && !event.shiftKey) {
          // Enter saves from a text field (or anywhere with Ctrl); on a button
          // it presses that button.
          const target = event.target;
          const inText = target instanceof HTMLInputElement && target.type === 'text';
          if (!inText && target !== form && !event.ctrlKey && !event.metaKey) return;
          trySave();
        } else {
          return;
        }
        event.preventDefault();
        event.stopPropagation();
      },
    };

    update();
    open(entry);
    commandList.refresh(); // now that it's on the screen, it knows which lines don't fit
    nameInput.focus();
    if (editing) nameInput.select();
  });
}

// ---------------------------------------------------------------------------
// Folder form

/**
 * Create or edit a sidebar folder. Resolves true once `save({ original, path, color })`
 * succeeded, false when cancelled. `parent` is where a new folder goes (null: the top level).
 * Editing can rename the folder and move it into another one.
 */
export function folderDialog({ overview = null, existing = null, parent = null, save } = {}) {
  return new Promise((resolve) => {
    const base = `td-folder-${++nextId}`;
    const editing = Boolean(existing);
    const folders = folderList(overview);
    let closed = false;
    let saving = false;
    let touchedName = false;

    const backdrop = make('div', 'backdrop');
    const form = attrs(make('form', 'dialog dialog-folder'), {
      role: 'dialog',
      'aria-modal': 'true',
      'aria-labelledby': `${base}-title`,
      tabindex: '-1',
      novalidate: true,
      autocomplete: 'off',
    });
    const header = make('div', 'dialog-header');
    header.append(attrs(make('h2', 'dialog-title', editing ? 'Edit folder' : 'New folder'), { id: `${base}-title` }));
    const body = make('div', 'dialog-body');

    const nameInput = textInput(`${base}-name`, { maxLength: MAX_FOLDER_CHARS, placeholder: 'e.g. work' });
    const nameHint = hint(`${base}-name-hint`, nameInput);
    body.append(field('Name', nameInput.id, nameInput, nameHint));

    // A folder can't go inside itself.
    const own = existing?.path ?? null;
    const inside = (path) => own !== null && (path === own || path.startsWith(`${own}/`));
    const parentSelect = folderChoice(`${base}-parent`, overview, existing ? existing.parent : parent, inside);
    body.append(field('Inside', parentSelect.id, parentSelect));

    const inherited = () => {
      const above = folders.find((folder) => folder.path === parentSelect.value);
      return normalizeHex(above?.hex) ?? normalizeHex(overview?.appearance?.folderHex);
    };
    const color = colorChooser({
      base: `${base}-color`,
      overview,
      initial: existing?.color ?? null,
      noneLabel: 'Auto',
      noneTitle: "No color of its own: the parent folder's, or the default folder color",
      onChange: () => changed(),
    });
    body.append(color.field);

    const previewIcon = make('span', 'preview-icon');
    const folderIcon = icon('folder', 'folder-svg');
    if (folderIcon) previewIcon.append(folderIcon);
    const previewName = make('span', 'preview-name');
    const preview = attrs(make('div', 'ws-preview folder-preview'), { 'aria-labelledby': `${base}-preview-label` });
    preview.append(previewIcon, previewName);
    body.append(group('Preview', `${base}-preview-label`, preview));
    body.append(make('div', 'field-hint', 'Folders only group workspaces in the sidebar; nothing on disk changes.'));

    const errorBox = attrs(make('div', 'dialog-error'), { role: 'alert' });
    errorBox.hidden = true;
    body.append(errorBox);

    const cancelButton = attrs(make('button', 'dialog-cancel', 'Cancel'), { type: 'button' });
    const saveButton = attrs(make('button', 'primary', editing ? 'Save' : 'Create'), { type: 'submit' });
    const actions = make('div', 'dialog-actions');
    actions.append(cancelButton, saveButton);
    form.append(header, body, actions);
    backdrop.append(form);

    nameInput.value = existing?.name ?? '';

    const nameError = () => {
      const name = nameInput.value.trim();
      if (!name) return touchedName ? 'Enter a name.' : null;
      if ([...name].length > MAX_FOLDER_CHARS) return `At most ${MAX_FOLDER_CHARS} characters.`;
      if (/[\\/]/.test(name)) return 'No / or \\ in a name: pick the folder it goes in under Inside.';
      // eslint-disable-next-line no-control-regex
      if (/[\u0000-\u001f\u007f-\u009f]/.test(name) || name === '.' || name === '..') return 'Pick another name.';
      return null;
    };
    const path = () => (parentSelect.value ? `${parentSelect.value}/${nameInput.value.trim()}` : nameInput.value.trim());

    const update = () => {
      const hex = color.hex() ?? inherited();
      if (hex) form.style.setProperty('--ws-color', hex);
      else form.style.removeProperty('--ws-color');
      const name = nameInput.value.trim();
      previewName.textContent = name || 'name';
      previewName.classList.toggle('placeholder', !name);
      showHint(nameHint, nameInput, nameError(), name ? `Saved as ${path()}` : null);
      color.update();
      saveButton.disabled = saving || !name || Boolean(nameError() || color.error());
      cancelButton.disabled = saving;
    };
    const showError = (text) => {
      errorBox.textContent = text || FALLBACK_ERROR;
      errorBox.hidden = false;
    };
    const changed = () => {
      errorBox.hidden = true;
      update();
    };

    const trySave = async () => {
      if (saving || closed) return;
      touchedName = true;
      color.touch();
      update();
      if (nameError()) {
        nameInput.focus();
        return;
      }
      if (color.error()) {
        color.focus();
        return;
      }
      saving = true;
      form.setAttribute('aria-busy', 'true');
      update();
      let failure = null;
      try {
        if (typeof save !== 'function') throw new Error('Saving is not available.');
        await save({ original: own, path: path(), color: color.value() });
      } catch (error) {
        failure = errorText(error);
      }
      saving = false;
      if (closed) return;
      form.removeAttribute('aria-busy');
      if (failure === null) {
        entry.close(true);
        return;
      }
      showError(failure);
      update();
      nameInput.focus({ preventScroll: true });
    };

    nameInput.addEventListener('input', changed);
    parentSelect.addEventListener('change', changed);
    cancelButton.addEventListener('click', () => {
      if (!saving) entry.close(false);
    });
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      trySave();
    });
    backdrop.addEventListener('mousedown', (event) => {
      if (event.target === backdrop) event.preventDefault();
    });

    const entry = {
      kind: 'dialog',
      el: backdrop,
      panel: form,
      done: (value) => {
        closed = true;
        resolve(value);
      },
      close: (value) => finish(entry, value),
      onKey(event) {
        if (event.isComposing || event.keyCode === 229) return;
        const key = String(event.key ?? '');
        if (key === 'Escape') {
          if (!saving) entry.close(false);
        } else if (key === 'Tab') {
          trapTab(event, form);
        } else if (key === 'Enter' && !event.altKey && !event.shiftKey) {
          const target = event.target;
          const inText = target instanceof HTMLInputElement && target.type === 'text';
          if (!inText && target !== form && !event.ctrlKey && !event.metaKey) return;
          trySave();
        } else {
          return;
        }
        event.preventDefault();
        event.stopPropagation();
      },
    };

    update();
    open(entry);
    nameInput.focus();
    if (editing) nameInput.select();
  });
}

// ---------------------------------------------------------------------------
// Worktree form

/** "a, b, c and 4 more", of { count, first }. */
function someOf({ count, first }) {
  const shown = first.slice(0, 3);
  const more = count - shown.length;
  return shown.join(', ') + (more ? ` and ${more} more` : '');
}

/**
 * The files a new worktree gets besides what's in git, with a box to leave them out. `look()` finds out
 * which (api.worktreeFiles); `changed()` is called when that's known. Nothing shows if there are none.
 */
function worktreeFiles(id, look, changed) {
  const box = attrs(make('input'), { id, type: 'checkbox' });
  const title = make('span');
  const label = attrs(make('label', 'check-row'), { for: id });
  label.append(box, title);
  const names = make('ul', 'worktree-file-names');
  const notes = make('div', 'worktree-file-notes');
  const element = attrs(make('div', 'field worktree-files'), { 'aria-live': 'polite' });
  element.hidden = true;
  const self = { element, box, looking: Boolean(look) };
  const show = (...parts) => {
    element.replaceChildren(...parts);
    element.hidden = false;
  };
  const note = (text, warn = false) => {
    if (text) notes.append(make('div', `field-hint${warn ? ' warn' : ''}`, text));
  };

  const slow = setTimeout(() => {
    if (self.looking) show(make('div', 'field-hint', 'Looking for files to copy…'));
  }, 400);
  const found = ({ files, bytes, large, logins, outside, other }) => {
    if (large) note("That's a lot, so it starts off.", true);
    note(files.count ? 'Listed in .worktreeinclude, and copied from the main worktree.' : 'No file that git ignores matches .worktreeinclude.');
    if (logins.count) note(`Left out: ${someOf(logins)}. ${logins.count > 1 ? 'They' : 'It'} can hold a CLI's login, which is never copied.`);
    if (outside.count) note(`Left out: ${someOf(outside)}. A link leads out of the repository there.`);
    if (other.count) note(`Left out: ${someOf(other)}. Only plain files are copied.`);
    if (!files.count) return show(notes);
    box.checked = !large;
    title.textContent = `Copy ${plural(files.count, 'file')} git ignores (${sizeText(bytes)})`;
    names.replaceChildren(...files.first.map((name) => make('li', '', name)));
    const more = files.count - files.first.length;
    if (more) names.append(make('li', 'more', `and ${more} more`));
    return show(label, names, notes);
  };
  if (look) {
    look()
      .then((files) => {
        if (files) found(files);
        else element.hidden = true;
      })
      .catch((error) => {
        note(`No files will be copied: ${errorText(error)}`, true);
        show(notes);
      })
      .finally(() => {
        clearTimeout(slow);
        self.looking = false;
        changed();
      });
  }
  return self;
}

/**
 * Make a worktree: another folder of the repository, on its own branch. Resolves true once
 * `save({ branch, base, path, workspace, copy })` succeeded, false when cancelled.
 * `current`: the branch checked out now; `branches`: the others; `folder`: where worktrees go;
 * `workspaceName`: the workspace it's made from (`like`), or the repository's name;
 * `files()`: which files git ignores it would get (`copy`: it gets them).
 */
export function worktreeDialog({ current = null, branches = [], folder = '', workspaceName = '', like = false, files = null, save } = {}) {
  return new Promise((resolve) => {
    const base = `td-worktree-${++nextId}`;
    let closed = false;
    let saving = false;
    let ownPath = false; // the user typed a folder; stop suggesting
    let ownName = false;

    const backdrop = make('div', 'backdrop');
    const form = attrs(make('form', 'dialog dialog-workspace'), {
      role: 'dialog',
      'aria-modal': 'true',
      'aria-labelledby': `${base}-title`,
      tabindex: '-1',
      novalidate: true,
      autocomplete: 'off',
    });
    const header = make('div', 'dialog-header');
    header.append(attrs(make('h2', 'dialog-title', 'New worktree'), { id: `${base}-title` }));
    const body = make('div', 'dialog-body');
    body.append(
      make(
        'p',
        'dialog-message',
        'Another folder of this repository on its own branch, so a second CLI can work without touching these files.',
      ),
    );

    const branchInput = textInput(`${base}-branch`, { mono: true, maxLength: 200, placeholder: 'e.g. feature/login' });
    const branchHint = hint(`${base}-branch-hint`, branchInput);
    body.append(field('Branch', branchInput.id, branchInput, branchHint));

    const baseSelect = attrs(make('select', 'folder-select'), { id: `${base}-base` });
    const option = (value, text) => {
      const node = make('option', '', text);
      node.value = value;
      return node;
    };
    baseSelect.append(option('', current ? `${current} (checked out now)` : 'What is checked out now'));
    for (const branch of branches) baseSelect.append(option(branch, branch));
    const baseHint = hint(`${base}-base-hint`, baseSelect);
    body.append(field('Starts from', baseSelect.id, baseSelect, baseHint));

    const pathInput = textInput(`${base}-path`, { mono: true });
    body.append(field('Folder', pathInput.id, pathInput));

    const nameInput = textInput(`${base}-name`, { maxLength: 64, placeholder: 'Leave empty to not save it' });
    const nameHint = hint(`${base}-name-hint`, nameInput);
    body.append(field('Save as workspace', nameInput.id, nameInput, nameHint));

    const extra = worktreeFiles(`${base}-copy`, files, () => update());
    body.append(extra.element);

    const errorBox = attrs(make('div', 'dialog-error'), { role: 'alert' });
    errorBox.hidden = true;
    body.append(errorBox);

    const cancelButton = attrs(make('button', 'dialog-cancel', 'Cancel'), { type: 'button' });
    const saveButton = attrs(make('button', 'primary', 'Create'), { type: 'submit' });
    const actions = make('div', 'dialog-actions');
    actions.append(cancelButton, saveButton);
    form.append(header, body, actions);
    backdrop.append(form);

    const slug = (text) => text.replace(/[^A-Za-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '');
    const nameError = () => {
      const name = nameInput.value.trim();
      return name && !NAME_RE.test(name) ? NAME_HINT : null;
    };
    const update = () => {
      const branch = branchInput.value.trim();
      const short = slug(branch);
      if (!ownPath) pathInput.value = `${folder}${folder.includes('\\') ? '\\' : '/'}${short}`;
      if (!ownName) nameInput.value = short ? slug(`${workspaceName}-${short.split('-').slice(-3).join('-')}`).slice(0, 64) : '';
      const exists = branches.includes(branch);
      showHint(branchHint, branchInput, /\s/.test(branch) ? 'No spaces in a branch name.' : null, exists ? 'This branch exists: the worktree opens it as it is.' : null);
      baseSelect.disabled = exists;
      showHint(nameHint, nameInput, nameError(), like ? `Listed next to ${workspaceName}, with its icon and color.` : null);
      saveButton.textContent = saving ? 'Creating…' : 'Create';
      // Nobody can say yes to files that aren't on show yet.
      saveButton.disabled = saving || extra.looking || !branch || /\s/.test(branch) || !pathInput.value.trim() || Boolean(nameError());
      cancelButton.disabled = saving;
      extra.box.disabled = saving;
    };
    const changed = () => {
      errorBox.hidden = true;
      update();
    };

    const trySave = async () => {
      if (saving || closed || saveButton.disabled) return;
      saving = true;
      form.setAttribute('aria-busy', 'true');
      update();
      let failure = null;
      try {
        await save({
          branch: branchInput.value.trim(),
          base: baseSelect.value || null,
          path: pathInput.value.trim(),
          workspace: nameInput.value.trim() || null,
          copy: extra.box.checked,
        });
      } catch (error) {
        failure = errorText(error);
      }
      saving = false;
      form.removeAttribute('aria-busy');
      if (failure === null) {
        entry.close(true);
        return;
      }
      errorBox.textContent = failure || FALLBACK_ERROR;
      errorBox.hidden = false;
      update();
      branchInput.focus({ preventScroll: true });
    };

    branchInput.addEventListener('input', changed);
    baseSelect.addEventListener('change', changed);
    pathInput.addEventListener('input', () => {
      ownPath = true;
      changed();
    });
    nameInput.addEventListener('input', () => {
      ownName = true;
      changed();
    });
    cancelButton.addEventListener('click', () => {
      if (!saving) entry.close(false);
    });
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      trySave();
    });
    backdrop.addEventListener('mousedown', (event) => {
      if (event.target === backdrop) event.preventDefault();
    });

    const entry = {
      kind: 'dialog',
      el: backdrop,
      panel: form,
      done: (value) => {
        closed = true;
        resolve(value);
      },
      close: (value) => finish(entry, value),
      onKey(event) {
        if (event.isComposing || event.keyCode === 229) return;
        const key = String(event.key ?? '');
        if (key === 'Escape') {
          if (!saving) entry.close(false);
        } else if (key === 'Tab') {
          trapTab(event, form);
        } else if (key === 'Enter' && event.target instanceof HTMLInputElement) {
          trySave();
        } else {
          return;
        }
        event.preventDefault();
        event.stopPropagation();
      },
    };

    update();
    open(entry);
    branchInput.focus();
  });
}

// ---------------------------------------------------------------------------
// Settings

const THEMES = [
  { id: 'dark', name: 'Dark' },
  { id: 'light', name: 'Light' },
  { id: 'system', name: 'As Windows' },
];
const BACKDROPS = [
  { id: 'none', name: 'None', detail: 'A solid window' },
  { id: 'mica', name: 'Mica', detail: 'Your wallpaper, blurred (Windows 11)' },
  { id: 'acrylic', name: 'Acrylic', detail: 'What is behind the window, blurred' },
];

/**
 * Settings: the theme ('dark', 'light' or 'system', as it is now), the window's backdrop and opacity, the default
 * folder color, and whether the taskbar button flashes (`flash`: as it is now).
 * `preview({ theme, backdrop, opacity })` is called on every change so the window can show it;
 * resolves true once `save({ theme, folderColor, backdrop, opacity, flash })` succeeded, false when
 * cancelled (the caller then puts the saved look back).
 */
export function settingsDialog({ overview = null, theme = 'dark', flash = true, preview = null, openSync = null, save } = {}) {
  return new Promise((resolve) => {
    const base = `td-settings-${++nextId}`;
    const appearance = overview?.appearance ?? {};
    const minOpacity = clamp(Number(appearance.minOpacity) || 20, 5, 100);
    const supported = { none: true, mica: appearance.mica !== false, acrylic: appearance.acrylic !== false };
    let backdropId = BACKDROPS.some((b) => b.id === appearance.backdrop) ? appearance.backdrop : 'none';
    let closed = false;
    let saving = false;

    const backdrop = make('div', 'backdrop');
    const form = attrs(make('form', 'dialog dialog-settings'), {
      role: 'dialog',
      'aria-modal': 'true',
      'aria-labelledby': `${base}-title`,
      tabindex: '-1',
      novalidate: true,
      autocomplete: 'off',
    });
    const header = make('div', 'dialog-header');
    header.append(attrs(make('h2', 'dialog-title', 'Settings'), { id: `${base}-title` }));
    const body = make('div', 'dialog-body');

    const section = (title) => body.append(make('h3', 'section-heading', title));

    section('Appearance');
    // Real radio buttons: the arrow keys and what's read out come with them.
    const themeGroup = attrs(make('div', 'choice-row'), { role: 'radiogroup', 'aria-labelledby': `${base}-theme-label` });
    const themeInputs = THEMES.map(({ id, name }) => {
      const input = attrs(make('input'), { type: 'radio', name: `${base}-theme`, value: id });
      input.checked = id === theme;
      input.addEventListener('change', () => changed());
      const label = make('label', 'choice');
      label.append(input, make('span', '', name));
      themeGroup.append(label);
      return input;
    });
    body.append(group('Theme', `${base}-theme-label`, themeGroup));

    // Backdrop: a radio group of three cards.
    const backdropGroup = attrs(make('div', 'backdrop-choices'), {
      role: 'radiogroup',
      'aria-labelledby': `${base}-backdrop-label`,
    });
    const backdropChoices = BACKDROPS.map((choice) => {
      const button = attrs(make('button', `backdrop-choice backdrop-${choice.id}`), {
        type: 'button',
        role: 'radio',
        'aria-checked': 'false',
        tabindex: '-1',
        title: supported[choice.id] ? choice.detail : `${choice.name} needs a newer Windows`,
      });
      button.disabled = !supported[choice.id];
      const sample = make('span', 'backdrop-sample');
      button.append(sample, make('span', 'backdrop-name', choice.name), make('span', 'backdrop-detail', choice.detail));
      return { id: choice.id, button };
    });
    backdropGroup.append(...backdropChoices.map((choice) => choice.button));
    body.append(group('Window backdrop', `${base}-backdrop-label`, backdropGroup));

    // Opacity of the window's background over the backdrop.
    const opacityInput = attrs(make('input', 'opacity-range'), {
      id: `${base}-opacity`,
      type: 'range',
      min: String(minOpacity),
      max: '100',
      step: '1',
    });
    opacityInput.value = String(clamp(Number(appearance.opacity) || Number(appearance.defaultOpacity) || 80, minOpacity, 100));
    const opacityValue = make('span', 'opacity-value');
    const opacityRow = make('div', 'opacity-row');
    opacityRow.append(opacityInput, opacityValue);
    const opacityHint = make('div', 'field-hint');
    body.append(field('Background opacity', opacityInput.id, opacityRow, opacityHint));

    section('Sidebar');
    const color = colorChooser({
      base: `${base}-folder-color`,
      overview,
      initial: appearance.folderColor ?? null,
      noneLabel: 'None',
      noneTitle: 'Folders without a color use the normal text color',
      onChange: () => changed(),
      label: 'Default folder color',
    });
    color.field.append(make('div', 'field-hint', "Folders without a color of their own (or a parent's) use this one."));
    body.append(color.field);

    section('When a session waits for you');
    const flashInput = attrs(make('input'), { id: `${base}-flash`, type: 'checkbox' });
    flashInput.checked = flash;
    const flashLabel = make('label', 'check-row');
    flashLabel.append(flashInput, make('span', '', 'Flash when a session starts waiting for you'));
    body.append(
      group(
        'Taskbar button',
        `${base}-flash-label`,
        flashLabel,
        make('div', 'field-hint', 'Only while you are in another program. How many tabs are waiting shows either way.'),
      ),
    );

    section('Your CLIs');
    const syncButton = attrs(make('button', 'settings-sync', 'Config sync…'), { type: 'button' });
    body.append(
      group(
        'Shared instructions and MCP servers',
        `${base}-sync-label`,
        syncButton,
        make('div', 'field-hint', 'Write them once, and give them to every CLI. You see every change before it is written.'),
      ),
    );

    const errorBox = attrs(make('div', 'dialog-error'), { role: 'alert' });
    errorBox.hidden = true;
    body.append(errorBox);

    const cancelButton = attrs(make('button', 'dialog-cancel', 'Cancel'), { type: 'button' });
    const saveButton = attrs(make('button', 'primary', 'Save'), { type: 'submit' });
    const actions = make('div', 'dialog-actions');
    actions.append(cancelButton, saveButton);
    form.append(header, body, actions);
    backdrop.append(form);

    const opacity = () => clamp(Math.round(Number(opacityInput.value) || 100), minOpacity, 100);
    const values = () => ({
      theme: themeInputs.find((input) => input.checked)?.value ?? theme,
      folderColor: color.value(),
      backdrop: backdropId,
      opacity: opacity(),
      flash: flashInput.checked,
    });
    const atFirst = JSON.stringify(values());
    let lastPreview = '';
    const sendPreview = () => {
      const look = { theme: values().theme, backdrop: backdropId, opacity: opacity() };
      const key = JSON.stringify(look);
      if (key === lastPreview || typeof preview !== 'function') return;
      lastPreview = key;
      try {
        preview(look);
      } catch (error) {
        console.warn('preview', error);
      }
    };

    const update = () => {
      for (const choice of backdropChoices) {
        const checked = choice.id === backdropId;
        choice.button.setAttribute('aria-checked', String(checked));
        choice.button.tabIndex = checked ? 0 : -1;
      }
      const solid = backdropId === 'none';
      opacityInput.disabled = solid || saving;
      opacityValue.textContent = `${opacity()}%`;
      opacityValue.classList.toggle('off', solid);
      opacityHint.textContent = solid
        ? 'Pick Mica or Acrylic to see through the window.'
        : 'Lower shows more of the backdrop. Text stays fully opaque.';
      color.update();
      saveButton.disabled = saving || Boolean(color.error());
      cancelButton.disabled = saving;
      sendPreview();
    };
    const changed = () => {
      errorBox.hidden = true;
      update();
    };
    const pick = (choice) => {
      if (choice.button.disabled) return;
      backdropId = choice.id;
      changed();
    };
    for (const choice of backdropChoices) choice.button.addEventListener('click', () => pick(choice));
    backdropGroup.addEventListener('keydown', (event) => {
      if (event.ctrlKey || event.altKey || event.metaKey) return;
      const usable = backdropChoices.filter((choice) => !choice.button.disabled);
      const index = usable.findIndex((choice) => choice.button === document.activeElement);
      if (index < 0) return;
      let target;
      if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') target = (index - 1 + usable.length) % usable.length;
      else if (event.key === 'ArrowRight' || event.key === 'ArrowDown') target = (index + 1) % usable.length;
      else return;
      event.preventDefault();
      pick(usable[target]);
      usable[target].button.focus();
    });
    opacityInput.addEventListener('input', changed);

    const trySave = async () => {
      if (saving || closed) return;
      color.touch();
      update();
      if (color.error()) {
        color.focus();
        return;
      }
      saving = true;
      form.setAttribute('aria-busy', 'true');
      update();
      let failure = null;
      try {
        if (typeof save !== 'function') throw new Error('Saving is not available.');
        await save(values());
      } catch (error) {
        failure = errorText(error);
      }
      saving = false;
      if (closed) return;
      form.removeAttribute('aria-busy');
      if (failure === null) {
        entry.close(true);
        return;
      }
      errorBox.textContent = failure;
      errorBox.hidden = false;
      update();
    };
    cancelButton.addEventListener('click', () => {
      if (!saving) entry.close(false);
    });
    // It opens on top of this one, which keeps what isn't saved yet.
    syncButton.addEventListener('click', async () => {
      if (saving || typeof openSync !== 'function') return;
      const next = await openSync(JSON.stringify(values()) !== atFirst);
      if (next === 'save') trySave();
      else if (next === 'close') entry.close(false);
    });
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      trySave();
    });
    backdrop.addEventListener('mousedown', (event) => {
      if (event.target === backdrop) event.preventDefault();
    });

    const entry = {
      kind: 'dialog',
      el: backdrop,
      panel: form,
      done: (value) => {
        closed = true;
        resolve(value);
      },
      close: (value) => finish(entry, value),
      onKey(event) {
        if (event.isComposing || event.keyCode === 229) return;
        const key = String(event.key ?? '');
        if (key === 'Escape') {
          if (!saving) entry.close(false);
        } else if (key === 'Tab') {
          trapTab(event, form);
        } else if (key === 'Enter' && !event.altKey && !event.shiftKey) {
          const target = event.target;
          const inText = target instanceof HTMLInputElement && target.type === 'text';
          if (!inText && target !== form && !event.ctrlKey && !event.metaKey) return;
          trySave();
        } else {
          return;
        }
        event.preventDefault();
        event.stopPropagation();
      },
    };

    update();
    open(entry);
    (themeInputs.find((input) => input.checked) ?? saveButton).focus();
  });
}

// ---------------------------------------------------------------------------
// Shared pieces of the folder and settings forms

/** overview.folders, parents before children: [{ path, name, depth, hex, ... }]. */
function folderList(overview) {
  return (Array.isArray(overview?.folders) ? overview.folders : []).filter(
    (folder) => folder && typeof folder.path === 'string' && folder.path,
  );
}

/**
 * A <select> of sidebar folders: "None (top level)" (value '') and every folder by its whole
 * path. `selected` is a path or null; `exclude(path)` hides folders (a folder's own subtree).
 */
function folderChoice(id, overview, selected, exclude = () => false) {
  const select = attrs(make('select', 'folder-select'), { id });
  select.append(Object.assign(make('option', '', TOP_LEVEL), { value: '' }));
  const folders = folderList(overview).filter((folder) => !exclude(folder.path));
  for (const folder of folders) {
    // The whole path, so the closed list says where it is: "work / clients".
    const option = make('option', '', folder.path.split('/').join(' / '));
    option.value = folder.path;
    option.title = folder.path;
    select.append(option);
  }
  // A folder that isn't in the list (it was just removed) still shows, so saving keeps it.
  if (selected && !folders.some((folder) => folder.path === selected) && !exclude(selected)) {
    select.append(Object.assign(make('option', '', selected), { value: selected }));
  }
  select.value = selected && !exclude(selected) ? selected : '';
  return select;
}

/**
 * Color swatches: "none" + overview.colors + a custom #RRGGBB box with a native picker.
 * Returns { field, value(), hex(), error(), update(), touch(), focus() }; value() is a color
 * name, "#rrggbb" or null.
 */
function colorChooser({ base, overview, initial, noneLabel, noneTitle, onChange, label = 'Color' }) {
  const colors = (Array.isArray(overview?.colors) ? overview.colors : []).filter((c) => c && c.name);
  let colorName = null;
  let touched = false;
  const swatches = attrs(make('div', 'swatches'), { role: 'group', 'aria-labelledby': `${base}-label` });
  const choices = [{ name: null, hex: null, button: choiceButton('swatch choice-none', noneLabel, noneTitle) }];
  for (const color of colors) {
    const hex = normalizeHex(color.value);
    const button = choiceButton('swatch', '', color.name);
    if (hex) button.style.setProperty('--swatch', hex);
    choices.push({ name: String(color.name), hex, button });
  }
  swatches.append(...choices.map((choice) => choice.button));
  const custom = textInput(`${base}-custom`, { className: 'custom-color', mono: true, maxLength: 7, placeholder: '#RRGGBB' });
  const picker = attrs(make('input', 'color-picker'), { type: 'color', title: 'Pick a color', 'aria-label': 'Pick a custom color' });
  const colorHint = hint(`${base}-hint`, custom);
  const box = group(label, `${base}-label`, swatches, customRow(custom, picker, colorHint));

  if (initial) {
    const text = String(initial).trim();
    const named = choices.find((choice) => choice.name !== null && choice.name.toLowerCase() === text.toLowerCase());
    if (named) colorName = named.name;
    else custom.value = text;
  }
  const hex = () =>
    colorName !== null ? (choices.find((choice) => choice.name === colorName)?.hex ?? null) : normalizeHex(custom.value);
  const error = () => {
    const text = custom.value.trim();
    return text && !normalizeHex(text) ? 'Use #RRGGBB, for example #a855f7.' : null;
  };
  picker.value = hex() ?? '#2dd4bf';

  const api = {
    field: box,
    value: () => colorName ?? normalizeHex(custom.value),
    hex,
    error,
    touch: () => {
      touched = true;
    },
    focus: () => custom.focus(),
    update: () => {
      const text = custom.value.trim();
      for (const choice of choices) {
        const pressed = choice.name === null ? colorName === null && !text : choice.name === colorName;
        choice.button.setAttribute('aria-pressed', String(pressed));
      }
      syncTabStop(swatches, choices);
      showHint(colorHint, custom, touched || text.length >= 7 ? error() : null, null);
    },
  };
  for (const choice of choices) {
    choice.button.addEventListener('click', () => {
      colorName = choice.name;
      custom.value = '';
      touched = false;
      if (choice.hex) picker.value = choice.hex;
      onChange();
    });
  }
  custom.addEventListener('input', () => {
    colorName = null;
    const value = normalizeHex(custom.value);
    if (value) picker.value = value;
    onChange();
  });
  custom.addEventListener('blur', () => {
    const value = normalizeHex(custom.value);
    if (value && custom.value !== value) custom.value = value;
    if (custom.value.trim()) touched = true;
    onChange();
  });
  const picked = () => {
    colorName = null;
    custom.value = String(picker.value).toLowerCase();
    onChange();
  };
  picker.addEventListener('input', picked);
  picker.addEventListener('change', picked);
  gridKeys(swatches, choices.map((choice) => choice.button));
  return api;
}

/** overview.layouts ({ id, name, panes }), or the built-in presets when it's missing. */
function layoutList(overview) {
  const list = [];
  for (const layout of Array.isArray(overview?.layouts) ? overview.layouts : []) {
    if (!layout || typeof layout.id !== 'string' || !layout.id) continue;
    if (list.some((known) => known.id === layout.id)) continue;
    const panes = Math.round(Number(layout.panes));
    list.push({
      id: layout.id,
      name: String(layout.name || layout.id),
      panes: Number.isFinite(panes) ? clamp(panes, 1, MAX_PANES) : 1,
    });
  }
  return list.length ? list : DEFAULT_LAYOUTS.map((layout) => ({ ...layout }));
}

/** A small picture of a layout: CSS boxes numbered like the "Pane N" rows. */
function layoutDiagram(layout) {
  const diagram = attrs(make('span', 'layout-diagram'), { 'aria-hidden': 'true' });
  if (LAYOUT_SHAPES.get(layout.id) === layout.panes) diagram.dataset.shape = layout.id;
  else diagram.style.gridTemplate = `minmax(0, 1fr) / repeat(${layout.panes}, minmax(0, 1fr))`;
  const boxes = [];
  for (let index = 0; index < layout.panes; index += 1) boxes.push(make('span', 'layout-box', String(index + 1)));
  diagram.append(...boxes);
  return { diagram, boxes };
}

/** A launch in its plain shape: { kind: 'shell' }, { kind: 'tool', tool, profile: null | name } or { kind: 'command', name }. */
function normalizeLaunch(launch) {
  if (launch?.kind === 'command' && launch.name) return { kind: 'command', name: String(launch.name) };
  if (!launch || launch.kind !== 'tool' || !launch.tool) return { kind: 'shell' };
  return { kind: 'tool', tool: String(launch.tool), profile: launch.profile ? String(launch.profile) : null };
}

/** Identifies a launch; used as a <select> option value and never parsed back. */
function launchKey(launch) {
  const plain = normalizeLaunch(launch);
  if (plain.kind === 'command') return `run:${plain.name}`;
  return plain.kind === 'shell' ? 'shell' : JSON.stringify([plain.tool, plain.profile]);
}

/**
 * What a pane can run: Shell, each tool, each profile ("Claude Code · work"). Ones whose tool isn't
 * installed are disabled. [{ key, label, launch, disabled, group }]. The commands come later: `paneSelect`.
 */
function launchChoices(overview) {
  const tools = (Array.isArray(overview?.tools) ? overview.tools : []).filter((tool) => tool && tool.id);
  const profiles = (Array.isArray(overview?.profiles) ? overview.profiles : []).filter(
    (profile) => profile && profile.name && profile.tool,
  );
  const toolName = (id) => String(tools.find((tool) => tool.id === id)?.name || id);
  const choices = [{ launch: { kind: 'shell' }, label: 'Shell', disabled: false, group: null }];
  for (const tool of tools) {
    const name = toolName(tool.id);
    choices.push({
      launch: { kind: 'tool', tool: String(tool.id), profile: null },
      label: tool.installed ? name : `${name} (not installed)`,
      disabled: !tool.installed,
      group: 'Tools',
    });
  }
  for (const profile of profiles) {
    const name = `${toolName(profile.tool)} · ${profile.name}`;
    choices.push({
      launch: { kind: 'tool', tool: String(profile.tool), profile: String(profile.name) },
      label: profile.installed ? name : `${name} (not installed)`,
      disabled: !profile.installed,
      group: 'Profiles',
    });
  }
  return choices.map((choice) => ({ ...choice, key: launchKey(choice.launch) }));
}

/**
 * A pane's <select>, set to `saved` (Shell when there's none). The saved choice
 * stays selectable even when its tool isn't installed, and a profile, tool or
 * command that's gone gets its own "(missing …)" option, so opening and saving the
 * dialog never changes a pane by itself. Returns { select, launch, offer }:
 * - `launch()`: what's chosen; a command has the `id` of its row in the dialog too.
 * - `offer(commands)`: the workspace's commands as they are now, [{ id, name, settled }]. A pane goes on running
 *   its command under another name. One whose command was missing takes a new one with its name once that is settled.
 */
function paneSelect(id, choices, saved) {
  const select = attrs(make('select', 'layout-pane-select'), { id });
  const initial = normalizeLaunch(saved);
  const initialKey = launchKey(initial);
  const own = choices.map((choice) => (choice.key === initialKey ? { ...choice, disabled: false } : choice));
  if (initial.kind === 'tool' && !own.some((choice) => choice.key === initialKey)) {
    const [what, name, group] = initial.profile ? ['profile', initial.profile, 'Profiles'] : ['tool', initial.tool, 'Tools'];
    own.push({ key: initialKey, launch: initial, label: `(missing ${what} ${name})`, disabled: false, group });
  }
  const groups = new Map();
  const values = new Map();
  for (const choice of own) {
    const option = make('option', '', choice.label);
    option.value = choice.key;
    option.disabled = choice.disabled;
    values.set(choice.key, choice.launch);
    if (!choice.group) {
      select.append(option);
      continue;
    }
    let optgroup = groups.get(choice.group);
    if (!optgroup) {
      optgroup = make('optgroup');
      optgroup.label = choice.group;
      groups.set(choice.group, optgroup);
      select.append(optgroup);
    }
    optgroup.append(option);
  }
  select.value = initialKey;

  const launch = () => values.get(select.value) ?? initial; // a command isn't in the list before the first `offer`
  const commandGroup = make('optgroup');
  commandGroup.label = 'Commands';
  let listed = '[]';
  const offer = (commands) => {
    const now = launch();
    const same = (command) => (now.id ? command.id === now.id : command.settled && command.name === now.name);
    const mine = now.kind === 'command' ? commands.find(same) : undefined;
    const offered = commands
      .filter((command) => command.name || command === mine)
      .map(({ id: command, name }) => ({ key: `command ${command}`, label: name || '(no name)', launch: { kind: 'command', name, id: command } }));
    if (now.kind === 'command' && !now.id && !mine) {
      offered.push({ key: launchKey(now), label: `(missing command ${now.name})`, launch: now });
    }
    // Only a pane that isn't in the chosen layout can lose its command: then it's a shell again.
    const commandKey = () => (mine ? `command ${mine.id}` : now.id ? 'shell' : launchKey(now));
    const key = now.kind === 'command' ? commandKey() : select.value;
    const names = JSON.stringify(offered.map((choice) => [choice.key, choice.label]));
    if (names === listed && select.value === key) return; // the list may be open: leave it alone
    listed = names;
    for (const option of commandGroup.children) values.delete(option.value);
    commandGroup.replaceChildren(
      ...offered.map((choice) => {
        values.set(choice.key, choice.launch);
        return Object.assign(make('option', '', choice.label), { value: choice.key });
      }),
    );
    if (offered.length) select.append(commandGroup);
    else commandGroup.remove();
    select.value = key;
  };
  return { select, launch, offer };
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

function make(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null && text !== '') node.textContent = String(text);
  return node;
}

function attrs(node, values) {
  for (const [key, value] of Object.entries(values)) {
    if (value == null || value === false) continue;
    node.setAttribute(key, value === true ? '' : String(value));
  }
  return node;
}

function clamp(value, low, high) {
  return Math.max(low, Math.min(value, high));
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

/** A field with a plain label, for groups of controls. */
function group(labelText, labelId, ...children) {
  const box = make('div', 'field');
  box.append(attrs(make('div', 'field-label', labelText), { id: labelId }), ...children);
  return box;
}

/** What is wrong with it goes beside it: a line that comes up below would move the button being clicked. */
function customRow(input, ...extra) {
  const row = make('div', 'custom-row');
  row.append(attrs(make('label', 'custom-label', 'Custom'), { for: input.id }), input, ...extra);
  return row;
}

function choiceButton(className, text, tooltip) {
  return attrs(make('button', className, text), {
    type: 'button',
    title: tooltip,
    'aria-label': tooltip,
    'aria-pressed': 'false',
    tabindex: '-1',
  });
}

/** One tab stop per choice group: the selected choice, else the first. */
function syncTabStop(container, choices) {
  if (container.contains(document.activeElement)) return;
  const buttons = choices.map((choice) => choice.button);
  const pressed = buttons.find((button) => button.getAttribute('aria-pressed') === 'true') ?? buttons[0];
  for (const button of buttons) button.tabIndex = button === pressed ? 0 : -1;
}

/** Arrow keys, Home and End move between the buttons of a choice grid. */
function gridKeys(container, buttons) {
  container.addEventListener('focusin', (event) => {
    if (!buttons.includes(event.target)) return;
    for (const button of buttons) button.tabIndex = button === event.target ? 0 : -1;
  });
  container.addEventListener('keydown', (event) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const index = buttons.indexOf(document.activeElement);
    if (index < 0) return;
    let target = null;
    switch (event.key) {
      case 'ArrowLeft':
        target = buttons[index - 1] ?? null;
        break;
      case 'ArrowRight':
        target = buttons[index + 1] ?? null;
        break;
      case 'ArrowUp':
        target = verticalNeighbor(buttons, index, -1);
        break;
      case 'ArrowDown':
        target = verticalNeighbor(buttons, index, 1);
        break;
      case 'Home':
        target = buttons[0];
        break;
      case 'End':
        target = buttons[buttons.length - 1];
        break;
      default:
        return;
    }
    event.preventDefault();
    if (target) target.focus();
  });
}

/** The button in the next row up or down whose center is nearest. */
function verticalNeighbor(buttons, index, dir) {
  const current = buttons[index].getBoundingClientRect();
  const middle = current.top + current.height / 2;
  const centerX = current.left + current.width / 2;
  const candidates = buttons
    .map((button) => ({ button, rect: button.getBoundingClientRect() }))
    .filter(({ rect }) => (dir > 0 ? rect.top > middle : rect.bottom < middle));
  if (candidates.length === 0) return null;
  const rowTop =
    dir > 0
      ? Math.min(...candidates.map(({ rect }) => rect.top))
      : Math.max(...candidates.map(({ rect }) => rect.top));
  const row = candidates.filter(({ rect }) => Math.abs(rect.top - rowTop) < 2);
  const distance = ({ rect }) => Math.abs(rect.left + rect.width / 2 - centerX);
  row.sort((a, b) => distance(a) - distance(b));
  return row[0].button;
}

/** "#RRGGBB" or "RRGGBB" → "#rrggbb"; anything else → null. */
function normalizeHex(text) {
  const value = String(text ?? '').trim();
  const withHash = /^[0-9a-fA-F]{6}$/.test(value) ? `#${value}` : value;
  return HEX_RE.test(withHash) ? withHash.toLowerCase() : null;
}

/** A workspace name from a folder's last part: "D:\code\my app" → "my-app". */
function suggestName(path) {
  const last = String(path).replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? '';
  return last.replace(/[^A-Za-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 64);
}

function errorText(error) {
  if (typeof error === 'string') return error || FALLBACK_ERROR;
  if (error && typeof error.message === 'string' && error.message) return error.message;
  return FALLBACK_ERROR;
}

// For prompts.js, whose dialogs share this stack, its focus rules and its look.
export { attrs, errorText, field, finish as closeOverlay, hint, make, open as openOverlay, showHint, textInput, trapTab };
