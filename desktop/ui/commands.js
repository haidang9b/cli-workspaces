// The commands saved in a workspace, as its dialog edits them: one row each, with the name and the line. Nothing
// here runs one. What may be saved is decided in src/config.rs (`check`), and said below the field it's about.

// dialogs.js imports this module too, so nothing of it may be used while loading.
import { attrs, hint, make, showHint, textInput } from './dialogs.js';
import { icon } from './icons.js';
import { button } from './reviewparts.js';
import { setTip } from './tooltip.js';

let nextId = 0;

/** Resolves when no mouse button is down, and the click it makes is over. */
let released = Promise.resolve();
let letGo = () => {};
window.addEventListener(
  'pointerdown',
  () => {
    letGo();
    released = new Promise((resolve) => (letGo = resolve));
  },
  true,
);
for (const type of ['pointerup', 'pointercancel', 'blur']) window.addEventListener(type, () => setTimeout(letGo));
// The list of a <select> can keep the button's way up to itself.
window.addEventListener('pointermove', (event) => event.buttons || letGo(), { passive: true });

/**
 * `saved`: the workspace's commands, [{ name, value }], where `value` is the line.
 * `check(commands)`: api.checkCommands.
 * `panesRunning(id)`: the numbers of the layout's panes that run the command with this id. One in use can't go.
 * `changed()`: something was typed, added or removed.
 * Returns `nodes` for the dialog, and:
 * - `commands()`: [{ id, name, settled }], as they're named now. `settled`: nobody is typing the name.
 * - `refused()`: says below each field what is wrong with it. Resolves to the first such field, or null.
 * - `changes()`: { commands, removeCommands, renamedCommands: [{ from, to }] }, for saving.
 * - `refresh()`: after something else in the dialog changed.
 */
export function createCommandList({ saved, check, panesRunning, changed }) {
  const list = make('div', 'command-list');
  const addButton = button('command-add', '', '', () => {
    const row = add(null);
    edited();
    row.name.focus();
  });
  addButton.append(icon('plus', 'button-svg'), 'Add a command');
  let rows = [];
  let asked = 0; // the latest question to `check`

  const nameOf = (row) => row.name.value.trim();
  const lineOf = (row) => row.line.value.trim();
  /** Added and left empty: as if it weren't there. */
  const empty = (row) => !row.saved && !nameOf(row) && !lineOf(row) && !panesRunning(row.id).length;
  const filled = () => rows.filter((row) => !empty(row));

  function add(command) {
    const id = ++nextId;
    const row = {
      id,
      saved: command,
      node: make('div', 'command-row'),
      name: attrs(textInput(`command-${id}-name`, { className: 'command-name', maxLength: 64, placeholder: 'dev' }), {
        'aria-label': 'Name of the command',
      }),
      line: attrs(textInput(`command-${id}-line`, { className: 'command-line', mono: true, placeholder: 'npm run dev' }), {
        'aria-label': 'Command',
      }),
      remove: button('icon-button command-remove', '', 'Remove this command', () => remove(row)),
      note: make('div', 'field-hint warn'),
      left: { name: false, line: false }, // what the user has been in: nobody likes to hear it before
      problems: { name: null, line: null },
    };
    row.nameHint = hint(`command-${id}-name-hint`, row.name);
    row.lineHint = hint(`command-${id}-line-hint`, row.line);
    row.note.setAttribute('role', 'status');
    row.note.hidden = true;
    row.remove.append(icon('trash', 'button-svg'));
    row.name.value = command?.name ?? '';
    row.line.value = command?.value ?? '';
    const fields = make('div', 'command-fields');
    fields.append(row.name, row.line, row.remove);
    row.node.append(fields, row.nameHint, row.lineHint, row.note);
    for (const part of ['name', 'line']) {
      row[part].addEventListener('input', edited);
      row[part].addEventListener('blur', async () => {
        // What is said now moves what is below it, and a button that moves while it's pressed never gets its click.
        await released;
        row.left[part] = true;
        edited();
      });
    }
    rows.push(row);
    list.append(row.node);
    return row;
  }

  function remove(row) {
    const panes = panesRunning(row.id);
    if (panes.length) {
      const [which, run] = panes.length === 1 ? [`Pane ${panes[0]}`, 'runs'] : [`Panes ${panes.join(' and ')}`, 'run'];
      row.note.textContent = `${which} of the layout ${run} it. Choose something else there first.`;
      row.note.hidden = false;
      return;
    }
    const next = rows[rows.indexOf(row) + 1];
    rows = rows.filter((other) => other !== row);
    (next?.remove ?? addButton).focus(); // while it's still there, or the focus is lost with it
    row.node.remove();
    edited();
  }

  /** Resolves to the first field that is refused, or null. */
  async function ask() {
    const turn = ++asked;
    const now = filled();
    const answers = await check(now.map((row) => ({ name: nameOf(row), value: lineOf(row) })));
    if (turn === asked) {
      for (const row of rows) row.problems = answers[now.indexOf(row)] ?? { name: null, line: null };
      refresh();
    }
    const at = answers.findIndex((answer) => answer.name || answer.line);
    return at < 0 ? null : now[at][answers[at].name ? 'name' : 'line'];
  }

  function edited() {
    changed();
    ask().catch(() => {}); // it's asked again before saving, which says what went wrong
  }

  function refresh() {
    for (const row of rows) {
      showHint(row.nameHint, row.name, row.left.name ? row.problems.name : null, null);
      showHint(row.lineHint, row.line, row.left.line ? row.problems.line : null, null);
      if (!panesRunning(row.id).length) row.note.hidden = true;
    }
    // A tooltip for what doesn't fit, but not for what may be a token.
    const fields = rows.flatMap((row) => ['name', 'line'].map((part) => [row[part], row.problems[part]]));
    const cut = fields.map(([input]) => input.scrollWidth > input.clientWidth);
    fields.forEach(([input, problem], index) => setTip(input, cut[index] && !problem ? input.value : ''));
  }

  for (const command of saved) add(command);

  return {
    nodes: [list, addButton],
    commands: () => rows.map((row) => ({ id: row.id, name: nameOf(row), settled: document.activeElement !== row.name })),
    async refused() {
      for (const row of rows) row.left = { name: true, line: true };
      return ask();
    },
    changes() {
      const now = filled().map((row) => ({ was: row.saved, name: nameOf(row), value: lineOf(row) }));
      return {
        commands: now
          .filter(({ was, name, value }) => was?.name !== name || was.value !== value)
          .map(({ name, value }) => ({ name, value })),
        removeCommands: saved.map(({ name }) => name).filter((name) => !now.some((command) => command.name === name)),
        renamedCommands: now
          .filter(({ was, name }) => was && was.name !== name)
          .map(({ was, name }) => ({ from: was.name, to: name })),
      };
    },
    refresh,
  };
}
