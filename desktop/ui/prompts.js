// Questions with more than a yes or no: pick from a list, fill in a line or two,
// choose between a few buttons. Names come from git and are untrusted text, so
// everything goes in through textContent.

import {
  attrs,
  closeOverlay,
  field,
  hint,
  make,
  openOverlay,
  showHint,
  textInput,
  trapTab,
} from './dialogs.js';
import { icon } from './icons.js';
import { errorText } from './parts.js';

const SHOWN = 200; // rows drawn at once; typing finds the others
let nextId = 0;

/** Close `entry` on a press that starts and ends outside the dialog. */
function closeOutside(backdrop, close) {
  let down = false;
  backdrop.addEventListener('mousedown', (event) => {
    down = event.target === backdrop;
    if (down) event.preventDefault();
  });
  backdrop.addEventListener('click', (event) => {
    if (down && event.target === backdrop) close();
    down = false;
  });
}

/**
 * Pick one from a list that gets shorter as you type. Resolves to { value, text }: the item's
 * `value` and what was typed, or null when dismissed.
 * `items`: [{ label, detail, under, icon, value, heading, always }], or a promise of them.
 *   heading: the title of the group it starts; always: stays whatever is typed; under: a second line.
 * `find(text)`: instead of `items`, gives the items for what was typed, for a list that isn't only searched by label.
 *   Those have an id, and may have here: where the user already is, so another one is selected first; draw(): the
 *   nodes of the row behind the icon, instead of label and detail; tip: its tooltip. An item can also be only
 *   { note }: a line between them that can't be picked.
 * `opened(redraw)`: for a list that changes while it's open. `redraw()` asks `find` again. The selected item stays
 *   selected; when it's gone, nothing is, so that Enter doesn't pick another one. Enter before there is any item
 *   picks the first that a redraw brings, unless something else is typed.
 * `search(text, on)`: instead of `items`, asks for them, for a list that is filtered elsewhere: when it opens, and
 *   whenever the text or the switch changes. Resolves to { items, more, none }: how many more there are, and what to
 *   say without any. The list stays as it is until the latest answer is there; Enter before that waits for it.
 * `toggle`: for `search`, the label of a switch under the field; `on` says how it stands.
 */
export function pickDialog({
  title = '', placeholder = '', items = [], find = null, opened = null, search = null, toggle = '',
} = {}) {
  return new Promise((resolve, reject) => {
    const base = `pick-${++nextId}`;
    let all = null; // null: not here yet
    let rows = []; // [{ node, item }] on show
    let drawn = new Map(); // 'row <id>' or 'heading <text>' -> its node
    let made = 0;
    let active = -1;
    let entered = false; // Enter came before what it's meant for: an item, or the answer to what was typed
    let asked = 0; // the latest question to `search`
    let waiting = false; // for its answer
    let left = 0; // how many that answer left out
    let none = ''; // what it says when it has nothing
    let closed = false;

    const backdrop = make('div', 'backdrop picker-backdrop');
    const dialog = attrs(make('div', 'dialog picker'), { role: 'dialog', 'aria-modal': 'true', 'aria-label': title, tabindex: '-1' });
    const input = attrs(textInput(`${base}-input`, { className: 'picker-input', placeholder }), {
      role: 'combobox',
      'aria-expanded': 'true',
      'aria-controls': `${base}-list`,
      'aria-label': title,
    });
    const list = attrs(make('div', 'picker-list'), { id: `${base}-list`, role: 'listbox', 'aria-label': title });
    const box = attrs(make('input'), { type: 'checkbox', role: 'switch' });
    const label = make('label', 'picker-switch');
    label.append(box, make('span', '', toggle));
    dialog.append(make('div', 'picker-title', title), input, ...(toggle ? [label] : []), list);
    backdrop.append(dialog);

    const activate = (index) => {
      rows[active]?.node.setAttribute('aria-selected', 'false');
      active = index;
      const row = rows[index]?.node;
      if (!row) {
        input.removeAttribute('aria-activedescendant');
        return;
      }
      row.setAttribute('aria-selected', 'true');
      input.setAttribute('aria-activedescendant', row.id);
      row.scrollIntoView({ block: 'nearest' });
    };

    const rowOf = (item) => {
      const node = attrs(make('div', 'picker-item'), { role: 'option', id: `${base}-${made++}`, 'aria-selected': 'false' });
      const svg = item.icon ? icon(item.icon, 'git-icon picker-icon') : null;
      if (svg) node.append(svg);
      if (item.draw) {
        node.append(...item.draw());
      } else {
        node.append(make('span', 'picker-label', item.label));
        if (item.detail) node.append(make('span', 'picker-detail', item.detail));
        if (item.under) node.append(make('span', 'picker-under', item.under));
        node.classList.toggle('two-lines', Boolean(item.under));
      }
      node.title = item.tip ?? [item.label, item.under, item.detail].filter(Boolean).join('\n');
      return node;
    };

    const render = ({ again = false } = {}) => {
      if (closed) return;
      if (all === null) {
        list.replaceChildren(make('p', 'picker-note', 'Loading…'));
        return;
      }
      const text = input.value.trim().toLowerCase();
      const words = text.split(/\s+/).filter(Boolean);
      let heading = '';
      const matching = [];
      for (const item of find ? find(input.value) : all) {
        heading = item.heading ?? heading;
        const named = () => words.every((word) => item.label.toLowerCase().includes(word));
        if (find || search || item.always || named()) matching.push({ item, heading });
      }
      const nodes = [];
      const before = { rows, drawn: again ? drawn : new Map(), selected: rows[active]?.item.id };
      rows = [];
      drawn = new Map();
      const add = (key, create) => {
        const node = before.drawn.get(key) ?? create();
        drawn.set(key, node);
        nodes.push(node);
        return node;
      };
      let group = '';
      for (const { item, heading: own } of matching.slice(0, SHOWN)) {
        if (item.note) {
          nodes.push(make('p', 'picker-note', item.note));
          continue;
        }
        if (own !== group) add(`heading ${own}`, () => make('div', 'picker-heading', own));
        group = own;
        rows.push({ node: add(`row ${item.id ?? rows.length}`, () => rowOf(item)), item });
      }
      const more = Math.max(0, matching.length - SHOWN) + left;
      if (more > 0) nodes.push(make('p', 'picker-note', `${more} more: type a part of the name`));
      if (!nodes.length) {
        const why = none || ((find ? text : all.length) ? 'Nothing has that name.' : 'There is nothing to pick.');
        nodes.push(make('p', 'picker-note', why));
      }
      // What stays isn't taken out, or a click on it just then would get lost.
      const stays = new Set(nodes);
      for (const node of [...list.childNodes]) if (!stays.has(node)) node.remove();
      nodes.forEach((node, at) => {
        if (list.childNodes[at] !== node) list.insertBefore(node, list.childNodes[at] ?? null);
      });
      if (again && before.rows.length) {
        active = rows.findIndex(({ item }) => item.id === before.selected);
        if (active < 0) input.removeAttribute('aria-activedescendant');
        return;
      }
      // What was typed in full, else the first match, else what is always there.
      const exact = rows.findIndex(({ item }) => text && !find && item.label.toLowerCase() === text);
      const match = rows.findIndex(({ item }) => !item.always && !item.here);
      active = -1;
      activate(exact >= 0 ? exact : (text || find) && match >= 0 ? match : rows.length ? 0 : -1);
    };

    const pick = (index) => {
      const item = rows[index]?.item;
      if (item) entry.close({ value: item.value, text: input.value.trim() });
    };
    /** Something came that Enter may have been waiting for. */
    const arrived = (how) => {
      render(how);
      if (entered) pick(active);
    };
    const fail = (err) => {
      reject(err); // first, so that closing doesn't resolve it
      entry.close(null);
    };
    const ask = () => {
      const turn = ++asked;
      waiting = true;
      search(input.value.trim(), box.checked).then(
        (answer) => {
          if (turn !== asked || closed) return;
          waiting = false;
          ({ items: all, more: left, none } = answer);
          arrived();
        },
        (err) => turn === asked && fail(err),
      );
    };
    const indexOf = (target) => rows.findIndex(({ node }) => node.contains(target));

    const changed = () => {
      entered = false;
      if (search) ask();
      else render();
    };
    input.addEventListener('input', changed);
    box.addEventListener('change', () => {
      input.focus();
      changed();
    });
    list.addEventListener('pointermove', (event) => {
      const index = indexOf(event.target);
      if (index >= 0 && index !== active) activate(index);
    });
    list.addEventListener('mousedown', (event) => event.preventDefault()); // the field keeps the focus
    list.addEventListener('click', (event) => pick(indexOf(event.target)));

    const entry = {
      kind: 'dialog',
      el: backdrop,
      panel: dialog,
      done(value) {
        closed = true;
        resolve(value);
      },
      close: (value) => closeOverlay(entry, value),
      onKey(event) {
        if (event.isComposing) return;
        const count = rows.length;
        const step = { ArrowDown: 1, ArrowUp: -1, PageDown: 10, PageUp: -10 }[event.key];
        if (event.key === 'Escape') entry.close(null);
        else if (event.key === 'Enter') {
          // While a search runs, the rows are those of what was typed before. Without any yet, it can't mean one.
          entered = waiting ? all !== null : !count;
          if (!waiting) pick(active);
        } else if (event.key === 'Tab' && toggle) (document.activeElement === box ? input : box).focus();
        else if (Math.abs(step) === 1 && count) activate((Math.max(active, step < 0 ? 0 : -1) + step + count) % count);
        else if (step && count) activate(Math.max(0, Math.min(count - 1, active + step)));
        else if (event.key !== 'Tab') return;
        event.preventDefault();
        event.stopPropagation();
      },
    };
    closeOutside(backdrop, () => entry.close(null));
    openOverlay(entry);
    input.focus();
    opened?.(() => arrived({ again: true }));
    if (search) ask();
    else {
      Promise.resolve(items).then((list) => {
        all = list;
        render();
      }, fail);
    }
    render();
  });
}

/**
 * Ask for a line or two of text. Resolves true once `save(values)` succeeded, false when cancelled;
 * when `save` rejects, its message is shown and the dialog stays.
 * `fields`: [{ name, label, value, placeholder, mono, optional, clean(text), hint(text) }].
 *   clean: turns what was typed into what is meant; hint: a remark about it, or null.
 */
export function promptDialog({ title = '', message = '', fields = [], confirmLabel = 'OK', busyLabel = confirmLabel, save }) {
  return new Promise((resolve) => {
    const base = `prompt-${++nextId}`;
    let saving = false;
    const backdrop = make('div', 'backdrop');
    const form = attrs(make('form', 'dialog dialog-prompt'), {
      role: 'dialog',
      'aria-modal': 'true',
      'aria-labelledby': `${base}-title`,
      tabindex: '-1',
      novalidate: true,
      autocomplete: 'off',
    });
    const header = make('div', 'dialog-header');
    header.append(attrs(make('h2', 'dialog-title', title), { id: `${base}-title` }));
    const body = make('div', 'dialog-body');
    if (message) body.append(make('p', 'dialog-message', message));
    const inputs = fields.map((one, index) => {
      const input = textInput(`${base}-${index}`, { mono: one.mono, maxLength: 1000, placeholder: one.placeholder });
      input.name = one.name;
      input.value = one.value ?? '';
      const note = hint(`${base}-${index}-hint`, input);
      body.append(field(one.label, input.id, input, note));
      return { ...one, input, note };
    });
    const errorBox = attrs(make('div', 'dialog-error'), { role: 'alert' });
    errorBox.hidden = true;
    body.append(errorBox);
    const cancel = attrs(make('button', 'dialog-cancel', 'Cancel'), { type: 'button' });
    const confirm = attrs(make('button', 'primary', confirmLabel), { type: 'submit' });
    const actions = make('div', 'dialog-actions');
    actions.append(cancel, confirm);
    form.append(header, body, actions);
    backdrop.append(form);

    const valueOf = ({ input, clean }) => (clean ? clean(input.value) : input.value).trim();
    const update = () => {
      for (const one of inputs) showHint(one.note, one.input, null, one.hint?.(valueOf(one), one.input.value) ?? null);
      confirm.disabled = saving || inputs.some((one) => !one.optional && !valueOf(one));
      confirm.textContent = saving ? busyLabel : confirmLabel;
      cancel.disabled = saving;
    };
    const trySave = async () => {
      if (saving || confirm.disabled) return;
      saving = true;
      update();
      let failure = null;
      try {
        await save(Object.fromEntries(inputs.map((one) => [one.name, valueOf(one)])));
      } catch (err) {
        failure = errorText(err);
      }
      saving = false;
      if (failure === null) {
        entry.close(true);
        return;
      }
      errorBox.textContent = failure;
      errorBox.hidden = false;
      update();
      inputs[0]?.input.focus({ preventScroll: true });
    };

    form.addEventListener('input', () => {
      errorBox.hidden = true;
      update();
    });
    form.addEventListener('submit', (event) => {
      event.preventDefault();
      trySave();
    });
    cancel.addEventListener('click', () => entry.close(false));

    const entry = {
      kind: 'dialog',
      el: backdrop,
      panel: form,
      done: resolve,
      close: (value) => closeOverlay(entry, value),
      onKey(event) {
        if (event.isComposing || event.keyCode === 229) return;
        if (event.key === 'Escape') {
          if (!saving) entry.close(false);
        } else if (event.key === 'Tab') trapTab(event, form);
        else if (event.key === 'Enter' && event.target instanceof HTMLInputElement) trySave();
        else return;
        event.preventDefault();
        event.stopPropagation();
      },
    };
    update();
    openOverlay(entry);
    inputs[0]?.input.select();
    inputs[0]?.input.focus();
  });
}

/**
 * A question with more than one way to go on. Resolves to the `value` of the button, or null.
 * `choices`: [{ label, title, value }]; the first is the one Enter picks. Without any there is only Close.
 */
export function choiceDialog({ title = '', message = '', choices = [] }) {
  return new Promise((resolve) => {
    const base = `choice-${++nextId}`;
    const backdrop = make('div', 'backdrop');
    const dialog = attrs(make('div', 'dialog dialog-choice'), {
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
    const actions = make('div', 'dialog-actions');
    const add = (className, label, tooltip, value) => {
      const node = attrs(make('button', className, label), { type: 'button', title: tooltip });
      node.addEventListener('click', () => entry.close(value));
      actions.append(node);
      return node;
    };
    const cancel = add('dialog-cancel', choices.length ? 'Cancel' : 'Close', null, null);
    // The first one stands at the end, where the main button always is.
    for (const { label, title: tooltip, value } of choices.slice(1).reverse()) add('', label, tooltip, value);
    const main = choices.length ? add('primary', choices[0].label, choices[0].title, choices[0].value) : cancel;
    dialog.append(header, body, actions);
    backdrop.append(dialog);

    const entry = {
      kind: 'dialog',
      el: backdrop,
      panel: dialog,
      done: resolve,
      close: (value) => closeOverlay(entry, value),
      onKey(event) {
        if (event.key === 'Escape') entry.close(null);
        else if (event.key === 'Tab') trapTab(event, dialog);
        else return; // Enter and Space press the button that has the focus
        event.preventDefault();
        event.stopPropagation();
      },
    };
    closeOutside(backdrop, () => entry.close(null));
    openOverlay(entry);
    main.focus();
  });
}
