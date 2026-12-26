// The start screen, while no tab is open: what to do next, as things to click. The workspaces used last, and the
// actions with their keys. The tabs of last time are lasttabs.js. Nothing starts before the user picks it.

import { action, keyCaps } from './actions.js';
import { icon } from './icons.js';
import { el } from './reviewparts.js';

const WORKSPACES = 6;
const ACTIONS = ['new-session', 'open-folder', 'new-workspace', 'resume', 'jump', 'shortcuts'];
const NAMES = { jump: 'Go to anything…', shortcuts: 'All shortcuts' };

function item(nodes, onClick) {
  const node = el('button', 'start-item');
  node.type = 'button';
  node.append(...nodes);
  node.addEventListener('click', () => onClick(node));
  return node;
}

/**
 * `root`: where the columns go. `run(id)` does an action; `open(name, node)` shows what can run in a workspace, at
 * `node`. Returns draw(workspaces): the list of api.overview(), the most recently used first.
 */
export function createStartScreen({ root, run, open }) {
  const start = el('section');
  const list = el('div', 'start-list');
  for (const id of ACTIONS) {
    const { name, keys, icon: symbol } = action(id);
    const nodes = [icon(symbol ?? 'search', 'button-svg'), el('span', 'start-name', NAMES[id] ?? name)];
    if (keys) nodes.push(keyCaps(keys));
    list.append(item(nodes, () => run(id)));
  }
  start.append(el('h2', null, 'Start'), list);
  const recent = el('section');
  const names = el('div', 'start-list');
  recent.append(el('h2', null, 'Workspaces used last'), names);
  root.append(recent, start);

  let shown = null;
  return function draw(workspaces) {
    const rows = workspaces.filter((ws) => ws.exists !== false).slice(0, WORKSPACES);
    const key = JSON.stringify(rows.map(({ name, symbol, hex, dir, used }) => [name, symbol, hex, dir, used]));
    if (key === shown) return; // a click on a row that is replaced just then would get lost
    shown = key;
    recent.hidden = !rows.length;
    names.replaceChildren(
      ...rows.map((ws) => {
        const symbol = el('span', 'ws-icon', ws.symbol ?? '');
        if (ws.hex) symbol.style.setProperty('--ws-color', ws.hex);
        const node = item([symbol, el('span', 'start-name', ws.name), el('span', 'start-detail', ws.used ?? '')], (at) => open(ws.name, at));
        node.title = ws.dir;
        return node;
      }),
    );
  };
}
