// The jump box (Ctrl+Shift+P), end to end: one list of the open tabs, the workspaces and the recent folders.
// Run with `build.cmd e2e`.

import assert from 'node:assert/strict';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';

import { openWindow, tempHome } from './window.mjs';

/** Workspaces and recent folders: when each was last used, in seconds. `sandbox` never was. */
const WORKSPACES = {
  api: { dir: 'backend', folder: 'work', icon: 'star', color: 'blue', used: 100 },
  docs: { dir: 'handbook', folder: 'Đà Nẵng', used: 200 },
  sandbox: { dir: 'scratch' },
  shop: { dir: 'store', folder: 'work', used: 300 },
};
const RECENT = { letters: 100, notes: 200 };

/**
 * Run `check` on a window with a shell of the workspace `api` in each of `tabs`, opened in that order. Each tab
 * is what its program calls itself.
 */
async function withPlaces(tabs, check) {
  const home = await tempHome();
  const at = (name) => path.join(home.projects, name);
  let window;
  try {
    for (const name of [...Object.values(WORKSPACES).map(({ dir }) => dir), ...Object.keys(RECENT)]) await mkdir(at(name));
    const config = Object.entries(WORKSPACES).map(([name, { dir, used: _used, ...rest }]) =>
      [`[workspaces.${name}]`, ...Object.entries({ dir: at(dir), ...rest }).map(([key, value]) => `${key} = ${JSON.stringify(value)}`)].join('\n'),
    );
    const used = Object.entries(WORKSPACES).filter(([, workspace]) => workspace.used);
    const state = {
      workspace_used: Object.fromEntries(used.map(([name, workspace]) => [name, workspace.used])),
      dir_used: Object.fromEntries(Object.entries(RECENT).map(([name, when]) => [at(name), when])),
    };
    for (const part of ['config', 'data']) await mkdir(path.join(home.root, 'cliws', part), { recursive: true });
    await writeFile(path.join(home.root, 'cliws', 'config', 'config.toml'), config.join('\n\n'));
    await writeFile(path.join(home.root, 'cliws', 'data', 'state.json'), JSON.stringify(state));

    window = await openWindow(home);
    for (const [index, title] of tabs.entries()) {
      await window.click('#workspace-list li', 'api');
      await window.click('.menu-item', 'Shell');
      await window.waitFor(`the prompt of tab ${index}`, (index) => />$/.test(window.cliws.tabs()[index]?.screen.trim() ?? ''), index);
      await window.type(`title ${title}`);
      await window.press('Enter');
      // Nothing more to come, and the user has seen it: it isn't waiting.
      await window.waitFor(
        `${title} to be quiet`,
        (index, title) => {
          const tab = window.cliws.tabs()[index];
          return tab.name === `api: ${title}` && tab.activity === 'seen' && /title .*>$/s.test(tab.screen.trim());
        },
        index,
        title,
      );
    }
    await check(window, { home, at });
  } finally {
    await window?.stop();
    await home.remove();
  }
}

async function openBox(window) {
  await window.press('p', { ctrl: true, shift: true });
  await window.waitFor('the box', () => document.activeElement?.matches('.picker .picker-input') && document.querySelector('.picker-item'));
}

/** What the box lists, in order: 'group: name', and which one is selected. */
async function listed(window) {
  const rows = await window.look(() => {
    let group = '';
    return [...document.querySelector('.picker-list').children].flatMap((node) => {
      if (node.matches('.picker-heading')) group = node.textContent;
      if (!node.matches('.picker-item')) return [];
      const name = `${group}: ${node.querySelector('.picker-label').textContent}`;
      return [{ name, selected: node.getAttribute('aria-selected') === 'true' }];
    });
  });
  return { names: rows.map(({ name }) => name), selected: rows.find(({ selected }) => selected)?.name };
}

/** Once the box has faded in. */
async function picture(window, name) {
  await window.waitFor('the box to stand still', () => !document.querySelector('.picker-backdrop').getAnimations({ subtree: true }).length);
  await window.screenshot(name);
}

const boxGone = (window) => window.waitFor('no box', () => !document.querySelector('.picker'));
const activeTab = async (window) => (await window.tabs()).find((tab) => tab.active)?.name;

// Each has its own window and directory, so they can run at the same time.
describe('Jump', { concurrency: 3 }, () => {
  test('the box opens over a terminal, what is typed stays in it, and Esc gives the keyboard back', async () => {
    await withPlaces(['one'], async (window) => {
      const screen = async () => (await window.tabs())[0].screen;
      const before = await screen();
      await openBox(window);
      await window.type('not for the program');
      await window.press('Escape');
      await boxGone(window);
      await window.type('echo back');
      await window.waitFor('the keys in the terminal', () => window.cliws.tabs()[0].screen.endsWith('echo back'));
      assert.equal(await screen(), `${before}echo back`);

      // The same from somewhere else.
      await window.click('#ws-search');
      await openBox(window);
      await window.type('api');
      await window.press('Escape');
      await boxGone(window);
      assert.deepEqual(await window.look(() => [document.activeElement.id, document.activeElement.value]), ['ws-search', '']);
      assert.deepEqual(window.problems, []);
    });
  });

  test('a key held a moment too long does nothing more than one that is let go', async () => {
    await withPlaces(['one', 'two'], async (window) => {
      // The browser prints with Ctrl+Shift+P, though not from here: look whether it would have got the key.
      await window.look(() => {
        window.unhandled = [];
        document.addEventListener('keydown', (event) => event.defaultPrevented || window.unhandled.push(event.key), true);
      });
      const screen = async (index) => (await window.tabs())[index].screen;
      const [one, two] = [await screen(0), await screen(1)];
      await window.press('p', { ctrl: true, shift: true, held: 3 });
      await window.waitFor('the box', () => document.querySelector('.picker-item'));
      await window.press('p', { ctrl: true, shift: true });
      assert.deepEqual(await window.look(() => window.unhandled), []);
      // Going back to the terminal, an Enter or Esc would answer the program that is waiting there.
      await window.press('Enter', { held: 3 });
      await boxGone(window);
      assert.equal(await activeTab(window), 'api: one');
      await window.type('x');
      await window.waitFor('the x', () => window.cliws.tabs()[0].screen.endsWith('x'));
      assert.equal(await screen(0), `${one}x`);
      await openBox(window);
      await window.press('Escape', { held: 3 }); // cmd clears the line with it
      await boxGone(window);
      await window.type('y');
      await window.waitFor('the y', () => window.cliws.tabs()[0].screen.endsWith('y'));
      assert.equal(await screen(0), `${one}xy`);
      assert.equal(await screen(1), two);
      assert.deepEqual(window.problems, []);
    });
  });

  test('it lists waiting tabs, the other tabs, workspaces and recent folders, each by last use', async () => {
    await withPlaces(['one', 'two', 'three'], async (window) => {
      const places = [
        'Workspaces: api',
        'Workspaces: shop',
        'Workspaces: docs',
        'Workspaces: sandbox',
        'Recent folders: notes',
        'Recent folders: letters',
      ];
      await window.press('PageDown', { ctrl: true });
      await window.waitFor('tab one', () => window.cliws.tabs()[0].active);
      await window.press('PageUp', { ctrl: true });
      await window.waitFor('tab three', () => window.cliws.tabs()[2].active);
      await openBox(window);
      const quiet = await listed(window);
      assert.deepEqual(quiet.names, ['Tabs: api: three', 'Tabs: api: one', 'Tabs: api: two', ...places]);
      // Without typing, Enter goes back and forth between the last two tabs.
      assert.equal(quiet.selected, 'Tabs: api: one');
      await window.press('Enter');
      await boxGone(window);
      assert.equal(await activeTab(window), 'api: one');

      // `two` prints something after the user has left it.
      await window.press('PageDown', { ctrl: true });
      await window.waitFor('tab two', () => window.cliws.tabs()[1].active);
      await window.type('ping -n 3 127.0.0.1 >nul & echo ready');
      await window.press('Enter');
      await window.press('PageDown', { ctrl: true });
      await window.waitFor('two to wait', () => {
        const two = window.cliws.tabs()[1];
        return /^ready\s.*>$/ms.test(two.screen.trim()) && two.name === 'api: two' && two.activity === 'waiting';
      });
      await openBox(window);
      const { names, selected } = await listed(window);
      assert.deepEqual(names, ['Waiting for you: api: two', 'Tabs: api: three', 'Tabs: api: one', ...places]);
      assert.equal(selected, 'Waiting for you: api: two');
      await picture(window, 'jump');
      await window.press('Enter');
      await boxGone(window);
      assert.equal(await activeTab(window), 'api: two');
      assert.deepEqual(window.problems, []);
    });
  });

  test('typing finds a tab, workspace or recent folder by each of its fields, and marks what matched', async () => {
    await withPlaces(['Fix the login', 'watch the build'], async (window) => {
      await window.press('r', { ctrl: true, shift: true });
      await window.waitFor('the name box', () => document.activeElement?.matches('.rename-input'));
      await window.press('a', { ctrl: true });
      await window.type('Dev server');
      await window.press('Enter');
      await window.waitFor('the new name', () => window.cliws.tabs()[1].name === 'Dev server');
      // What the program says that isn't in front counts too.
      await window.press('l', { ctrl: true, shift: true });
      await window.click('.menu-item', '2 side by side');
      await window.click('.pane-choice', 'Shell');
      await window.waitFor('the second shell', () => window.cliws.tabs()[1].panes[1]?.focused && />$/.test(window.cliws.tabs()[1].panes[1].screen.trim()));

      await openBox(window);
      const find = async (text) => {
        await window.fill('.picker-input', text);
        const marks = await window.look(() => [...document.querySelectorAll('.picker-item mark')].map((mark) => mark.textContent));
        return { names: (await listed(window)).names, marks: [...new Set(marks)] };
      };
      const login = 'Tabs: api: Fix the login';
      for (const [text, names, marks] of [
        ['LOGIN', [login], ['login']],
        ['dev serv', ['Tabs: Dev server'], ['Dev', 'serv']],
        ['watch', ['Tabs: Dev server'], ['watch']], // what its program says
        ['api', ['Tabs: Dev server', login, 'Workspaces: api'], ['api']], // the workspace of the tabs
        ['da nang', ['Workspaces: docs'], ['Đà', 'Nẵng']], // the folder it's in
        ['đà NẴNG', ['Workspaces: docs'], ['Đà', 'Nẵng']],
        ['work shop', ['Workspaces: shop'], ['shop', 'work']],
        ['scratch', ['Workspaces: sandbox'], ['scratch']], // its directory
        ['projects', [], []], // where its directory is, like that of all others
        ['LETT', ['Recent folders: letters'], ['lett']],
      ]) {
        assert.deepEqual(await find(text), { names, marks }, text);
      }
      await find('api');
      await picture(window, 'jump-search');
      await find('no such place');
      assert.match(await window.look(() => document.querySelector('.picker-list').textContent), /^Nothing/);

      // The sidebar's own search finds names the same way.
      await window.press('Escape');
      await boxGone(window);
      await window.fill('#ws-search', 'da nang');
      const sidebar = () => [...document.querySelectorAll('#workspace-list li')].map((row) => row.querySelector('.folder-name, .ws-name').textContent);
      assert.deepEqual(await window.look(sidebar), ['Đà Nẵng', 'docs']);
      assert.deepEqual(await window.look(() => [...document.querySelectorAll('#workspace-list mark')].map((mark) => mark.textContent)), ['Đà', 'Nẵng']);
      assert.deepEqual(window.problems, []);
    });
  });

  test('a workspace or recent folder opens its menu, and only a second choice starts something', async () => {
    await withPlaces(['one'], async (window, { at }) => {
      const menu = (title) =>
        window.waitFor(`the menu of ${title}`, (title) => document.querySelector('.menu .menu-title')?.textContent === title, title);
      const inTerminal = () => window.look(() => document.activeElement.closest('.terminal-pane') !== null);
      const jumpTo = async (text) => {
        await openBox(window);
        await window.type(text);
      };
      await window.press('b', { ctrl: true, shift: true }); // the sidebar can be hidden
      await jumpTo('sandbox');
      await window.press('Enter');
      await menu('sandbox');
      await window.screenshot('jump-workspace');
      await window.press('Escape');
      await window.waitFor('no menu', () => !document.querySelector('.menu'));
      assert.equal(await inTerminal(), true);

      // Enter held a moment too long isn't a second choice.
      await jumpTo('sandbox');
      await window.press('Enter', { held: 3 });
      await menu('sandbox');
      assert.equal((await window.tabs()).length, 1);
      await window.press('Escape');

      await jumpTo('letters');
      await window.click('.picker-item', 'letters');
      await menu('letters');
      assert.equal((await window.tabs()).length, 1);
      await window.press('Enter');
      await window.waitFor('a shell there', () => window.cliws.tabs()[1]?.running);
      assert.equal((await window.tabs())[1].dir, at('letters'));

      // Its directory is gone: the box says so, as the sidebar does.
      await rm(at('notes'), { recursive: true });
      await window.reload();
      await jumpTo('notes');
      await window.press('Enter');
      await window.waitFor('the reason', () => /notes doesn't exist anymore/.test(document.querySelector('#status-left').textContent));
      assert.deepEqual(await window.tabs(), []);
      assert.deepEqual(window.problems, []);
    });
  });

  test('a tab that closes while the box is open leaves it, and no other place is picked instead', async () => {
    await withPlaces(['one', 'two'], async (window, { at }) => {
      // Starting a program can take a while. Its directory is gone by then, so it fails, and its tab closes.
      await window.look(() => {
        const send = window.fetch;
        window.fetch = async (url, ...rest) => {
          if (String(url).includes('open_session')) await new Promise((resolve) => (window.goOn = resolve));
          return send(url, ...rest);
        };
      });
      const starting = async (workspace, dir) => {
        await window.click('#workspace-list li', workspace);
        await window.click('.menu-item', 'Shell');
        await window.waitFor('the start', () => window.goOn);
        await rm(at(dir), { recursive: true });
        await openBox(window);
        const { names, selected } = await listed(window);
        assert.deepEqual(names.slice(0, 3), [`Tabs: ${workspace}: shell`, 'Tabs: api: two', 'Tabs: api: one']);
        assert.equal(selected, 'Tabs: api: two');
      };
      const fails = async () => {
        await window.look(() => {
          window.goOn();
          window.goOn = null;
        });
        await window.waitFor('its tab to close', () => window.cliws.tabs().length === 2);
      };

      // The selected one: then nothing is selected, and Enter picks nothing.
      await starting('sandbox', 'scratch');
      await window.press('ArrowUp');
      assert.equal((await listed(window)).selected, 'Tabs: sandbox: shell');
      await fails();
      const left = await listed(window);
      assert.deepEqual(left.names.slice(0, 3), ['Tabs: api: two', 'Tabs: api: one', 'Workspaces: api']);
      assert.equal(left.selected, undefined);
      await window.press('Enter');
      assert.deepEqual(await listed(window), left);
      await window.press('ArrowUp');
      assert.equal((await listed(window)).selected, 'Recent folders: letters');
      // The terminal that had the keyboard is gone, so the one on show gets it.
      await window.press('Escape');
      await boxGone(window);
      assert.equal(await activeTab(window), 'api: two');
      await window.type('echo here');
      await window.waitFor('the keys', () => window.cliws.tabs()[1].screen.endsWith('echo here'));

      // Another one: a click on a row that stays where it is isn't lost.
      await window.click('#workspace-list li', 'docs');
      await window.click('.menu-item', 'Shell');
      await window.waitFor('the start', () => window.goOn);
      await rm(at('handbook'), { recursive: true });
      await window.press('PageUp', { ctrl: true });
      await openBox(window);
      assert.deepEqual((await listed(window)).names.slice(0, 3), ['Tabs: api: two', 'Tabs: docs: shell', 'Tabs: api: one']);
      await window.click('.picker-item', 'api: two', { holding: fails });
      await boxGone(window);
      assert.equal(await activeTab(window), 'api: two');

      // The selected one stays selected, also when the rows move under the mouse button.
      await starting('shop', 'store');
      await window.click('.picker-item', 'api: one', { holding: fails });
      const after = await listed(window);
      assert.deepEqual(after.names.slice(0, 3), ['Tabs: api: two', 'Tabs: api: one', 'Workspaces: api']);
      assert.equal(after.selected, 'Tabs: api: one');
      await window.press('Enter');
      await boxGone(window);
      assert.equal(await activeTab(window), 'api: one');
      assert.deepEqual(window.problems, []);
    });
  });
});
