// The list of keys (Ctrl+Shift+/): every shortcut in one place, by what it's for, with a box to find one.
// It comes from actions.js, so it can't list a key that does something else.

import { ACTIONS, MORE_KEYS, keyCaps } from './actions.js';
import { attrs, closeOverlay, make, openOverlay, textInput, trapTab } from './dialogs.js';
import { matchesWords, searchWords } from './matching.js';

/** Resolves when it's closed. */
export function shortcutsDialog() {
  return new Promise((resolve) => {
    const rows = [
      ...ACTIONS.filter((one) => one.keys).map(({ group, name, keys }) => ({ group, name, keys: [keys] })),
      ...MORE_KEYS,
    ];
    const groups = [...new Set(rows.map((row) => row.group))];

    const backdrop = make('div', 'backdrop');
    const dialog = attrs(make('div', 'dialog dialog-shortcuts'), {
      role: 'dialog',
      'aria-modal': 'true',
      'aria-labelledby': 'shortcuts-title',
      tabindex: '-1',
    });
    const header = make('div', 'dialog-header');
    const search = attrs(textInput('shortcuts-search', { placeholder: 'Find a shortcut' }), { 'aria-label': 'Find a shortcut' });
    header.append(attrs(make('h2', 'dialog-title', 'Keyboard shortcuts'), { id: 'shortcuts-title' }), search);
    const body = make('div', 'dialog-body');
    const columns = make('div', 'shortcut-groups'); // of its own: columns in what scrolls would go on sideways
    const none = make('p', 'picker-note', 'No shortcut has that name.');
    const drawn = groups.map((group) => {
      const section = make('section', 'shortcut-group');
      const list = make('dl', 'shortcut-list');
      const lines = rows
        .filter((row) => row.group === group)
        .map((row) => {
          const line = make('div', 'shortcut');
          const keys = make('dd', 'shortcut-keys');
          row.keys.forEach((one, i) => {
            if (i && row.between) keys.append(make('span', 'shortcut-between', row.between));
            keys.append(keyCaps(one));
          });
          line.append(make('dt', '', row.name), keys);
          list.append(line);
          return { line, texts: [row.name, group, ...row.keys] };
        });
      section.append(make('h3', 'section-heading', group), list);
      return { section, lines };
    });
    columns.append(...drawn.map(({ section }) => section));
    body.append(columns, none);
    const close = attrs(make('button', 'dialog-cancel', 'Close'), { type: 'button' });
    const actions = make('div', 'dialog-actions');
    actions.append(close);
    dialog.append(header, body, actions);
    backdrop.append(dialog);

    const filter = () => {
      const words = searchWords(search.value);
      for (const { section, lines } of drawn) {
        for (const { line, texts } of lines) line.hidden = !matchesWords(words, ...texts);
        section.hidden = lines.every(({ line }) => line.hidden);
      }
      none.hidden = drawn.some(({ section }) => !section.hidden);
    };
    search.addEventListener('input', filter);
    filter();

    const entry = {
      kind: 'dialog',
      el: backdrop,
      panel: dialog,
      done: resolve,
      close: () => closeOverlay(entry, undefined),
      onKey(event) {
        if (event.key === 'Escape') entry.close();
        else if (event.key === 'Tab') trapTab(event, dialog);
        else return;
        event.preventDefault();
        event.stopPropagation();
      },
    };
    close.addEventListener('click', () => entry.close());
    backdrop.addEventListener('mousedown', (event) => {
      if (event.target !== backdrop) return;
      event.preventDefault();
      entry.close();
    });
    openOverlay(entry);
    search.focus();
  });
}
