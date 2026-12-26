// The jump box (Ctrl+Shift+P), end to end: one list of the open tabs, the workspaces, the recent folders and the files
// of the active tab.
// Run with `build.cmd e2e`.

import assert from 'node:assert/strict';
import { mkdir, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';

import { waitForDocument, waitForRow, withProject } from './project.mjs';
import { WINDOWS, openWindow, tempHome } from './window.mjs';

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

/** The files the box lists for `text`, once they were looked for: 'name | directory'. */
async function filesFor(window, text) {
  await window.fill('.picker-input', text);
  await window.waitFor(`the files for ${text}`, () => !document.querySelector('.picker-list').textContent.includes('Looking for files'));
  return filesListed(window);
}

function filesListed(window) {
  return window.look(() => {
    const rows = [...document.querySelector('.picker-list').children];
    const files = rows.slice(rows.findIndex((node) => node.matches('.picker-heading') && node.textContent === 'Files') + 1);
    if (files.length === rows.length) return [];
    const next = files.findIndex((node) => node.matches('.picker-heading')); // the actions
    if (next >= 0) files.length = next;
    return files.filter((node) => node.matches('.picker-item')).map((node) => [...node.querySelectorAll('.picker-label, .picker-detail')].map((part) => part.textContent).join(' | '));
  });
}

/** Once the box has faded in. */
async function picture(window, name) {
  await window.waitFor('the box to stand still', () => !document.querySelector('.picker-backdrop').getAnimations({ subtree: true }).length);
  await window.screenshot(name);
}

/** Whether the box says that it's still looking for files. */
const looking = (window) => window.look(() => document.querySelector('.picker-list').textContent.includes('Looking for files'));

const boxGone = (window) => window.waitFor('no box', () => !document.querySelector('.picker'));
const activeTab = async (window) => (await window.tabs()).find((tab) => tab.active)?.name;

/**
 * From now on a program takes a while to start: until `letStartsFail`. When its directory is gone by then, it
 * fails, and its tab closes.
 */
async function holdStarts(window) {
  await window.look(() => {
    const send = window.fetch;
    window.fetch = async (url, ...rest) => {
      if (String(url).includes('open_session')) await new Promise((resolve) => (window.goOn = resolve));
      return send(url, ...rest);
    };
  });
}

/** `left`: how many tabs there are when its tab has closed. */
async function letStartsFail(window, left) {
  await window.look(() => {
    window.goOn();
    window.goOn = null;
  });
  await window.waitFor('its tab to close', (left) => window.cliws.tabs().length === left, left);
}

// Each has its own window and directory, so they can run at the same time.
describe('Jump', { concurrency: WINDOWS }, () => {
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
      await window.waitFor('nothing', () => document.querySelector('.picker-list').textContent.startsWith('Nothing')); // files take a moment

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
      await holdStarts(window);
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
      const fails = () => letStartsFail(window, 2);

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

  test('typing finds files of the active tab by name and parts of the path, and Enter opens one in Files', async () => {
    const files = {
      '.gitignore': 'out/\n',
      'docs/render.md': '# Drawing\n',
      'src/tui/app.rs': 'fn app() {}\n',
      'src/tui/render.rs': 'fn draw() {}\n',
      '.codex/auth.json': '{ "tokens": "not for anyone" }\n',
      '.codex/config.toml': 'model = "x"\n',
    };
    for (let i = 100; i < 400; i++) files[`src/parts/part-${i}.txt`] = `${i}\n`;
    await withProject({ files, uncommitted: { 'out/render.log': 'x\n' } }, async (window) => {
      // The panel makes the terminal narrower, so its lines break elsewhere.
      const screen = async () => (await window.tabs())[0].screen.replace(/\s+/g, '');
      const before = await screen();
      await openBox(window);
      assert.deepEqual(await filesListed(window), []);
      const drawing = 'render.rs | src/tui';
      for (const [text, found] of [
        ['RENDER', ['render.md | docs', drawing]], // not what git ignores
        ['tui rend', [drawing]],
        ['src/tui/re', [drawing]],
        ['tui\\render', [drawing]], // as Windows writes it
        ['config', ['config.toml | .codex']],
        ['auth', []], // a login
        ['no such file', []],
      ]) {
        assert.deepEqual(await filesFor(window, text), found, text);
      }
      assert.match(await window.look(() => document.querySelector('.picker-list').textContent), /^Nothing/);

      // Many: the first ones, and that there are more.
      const parts = await filesFor(window, 'part');
      assert.equal(parts.length, 50);
      assert.equal(parts[0], 'part-100.txt | src/parts');
      assert.match(await window.look(() => document.querySelector('.picker-list').lastChild.textContent), /^There are more/);

      await filesFor(window, 'tui/ren');
      assert.deepEqual(await window.look(() => [...document.querySelectorAll('.picker-item mark')].map((mark) => mark.textContent)), ['ren', 'tui']);
      await filesFor(window, 'ren');
      await picture(window, 'jump-files');
      await filesFor(window, 'tui ren');
      assert.equal((await listed(window)).selected, 'Files: render.rs');
      await window.press('Enter');
      await boxGone(window);
      await waitForDocument(window, 'src/tui/render.rs');
      const typing = () => document.activeElement.closest('.documents') !== null;
      await window.waitFor('the keyboard in the file', typing);
      await window.waitFor('the text', () => document.querySelector('.code-view .view-line'));
      await waitForRow(window, 'render.rs');
      await window.screenshot('jump-file-open');

      // From another view too, and with a click.
      await window.press('g', { ctrl: true, shift: true });
      await window.waitFor('the changes', () => !document.querySelector('.files-view').getClientRects().length);
      await openBox(window);
      await filesFor(window, 'render');
      await window.click('.picker-item', 'render.md');
      await waitForDocument(window, 'docs/render.md');
      await window.waitFor('the page', () => document.querySelector('.files-view h1')?.textContent === 'Drawing');

      assert.equal((await window.tabs()).length, 1);
      assert.equal(await screen(), before);
      assert.deepEqual(window.problems, []);
    });
  });

  test('files that come in late go below the rest, are of what was typed last, and leave the selected row where it is', async () => {
    const files = { 'alpha.txt': 'one\n', 'alps/alpha-2.txt': 'two\n', 'beta.txt': 'three\n' };
    await withProject({ files, repo: false, also: { alp: 'alps', alpine: 'alps' } }, async (window) => {
      // A search in a huge directory: its answer waits until the test lets it go.
      await window.look(() => {
        window.searches = [];
        window.held = [];
        const send = window.fetch;
        window.fetch = async (url, options) => {
          const answer = await send(url, options);
          if (String(url).includes('file_find')) {
            window.searches.push(JSON.parse(options.body).query);
            await new Promise((resolve) => window.held.push(resolve));
          }
          return answer;
        };
      });
      const held = () => window.waitFor('a search', () => window.held.length > 0);
      const answer = () => window.look(() => window.held.shift()());
      const selectedAt = () => window.look(() => document.querySelector('.picker-item[aria-selected="true"]').getBoundingClientRect().top);

      await openBox(window);
      await window.type('al');
      await held();
      assert.deepEqual(await listed(window), { names: ['Workspaces: alp', 'Workspaces: alpine'], selected: 'Workspaces: alp' });
      assert.equal(await looking(window), true);
      await window.press('ArrowDown');
      const top = await selectedAt();
      await answer();
      await window.waitFor('the files', () => document.querySelectorAll('.picker-item').length === 4);
      assert.deepEqual(await listed(window), {
        names: ['Workspaces: alp', 'Workspaces: alpine', 'Files: alpha.txt', 'Files: alpha-2.txt'],
        selected: 'Workspaces: alpine',
      });
      assert.equal(await selectedAt(), top);

      // Typed on while a search runs: its answer is dropped, and only what was typed in the end is searched.
      await window.type('p');
      await held();
      await window.type('ha-2');
      await answer();
      await held();
      assert.deepEqual([await filesListed(window), await looking(window)], [[], true]);
      await answer();
      await window.waitFor('the file', () => document.querySelector('.picker-item'));
      assert.deepEqual(await listed(window), { names: ['Files: alpha-2.txt'], selected: 'Files: alpha-2.txt' });
      assert.deepEqual(await window.look(() => window.searches), ['al', 'alp', 'alpha-2']);

      // Enter before anything is there opens the first file that comes, unless something else is typed.
      await window.fill('.picker-input', 'bet');
      await held();
      await window.press('Enter');
      await window.type('a');
      await answer();
      await held();
      await answer();
      await window.waitFor('the file', () => document.querySelector('.picker-item'));
      assert.deepEqual(await listed(window), { names: ['Files: beta.txt'], selected: 'Files: beta.txt' });
      await window.fill('.picker-input', 'beta');
      await held();
      await window.press('Enter');
      assert.deepEqual(await listed(window), { names: [], selected: undefined });
      await answer();
      await boxGone(window);
      await waitForDocument(window, 'beta.txt');
      assert.deepEqual(window.problems, []);
    });
  });

  test('only a tab has files to find: they leave with it, and a directory that is gone says why', async () => {
    await withPlaces([], async (window, { at }) => {
      await writeFile(path.join(at('scratch'), 'only-there.txt'), 'x');
      // The window looks at its git status now and then, which holds on to it for a moment.
      const remove = (name) => rm(at(name), { recursive: true, maxRetries: 20, retryDelay: 100 });
      const said = () => window.look(() => document.querySelector('.picker-list').textContent);
      // A workspace that is selected, but not open.
      await window.click('#workspace-list li', 'sandbox');
      await window.waitFor('the menu', () => document.querySelector('.menu-item'));
      await window.press('Escape');
      await window.waitFor('no menu', () => !document.querySelector('.menu'));
      await openBox(window);
      await window.type('only');
      assert.equal(await said(), 'Nothing has that name.');
      await window.press('Escape');

      await holdStarts(window);
      const start = async (workspace) => {
        await window.click('#workspace-list li', workspace);
        await window.click('.menu-item', 'Shell');
        await window.waitFor('the start', () => window.goOn);
      };
      await start('sandbox');
      await openBox(window);
      assert.deepEqual(await filesFor(window, 'only'), ['only-there.txt | ']);
      await remove('scratch');
      await letStartsFail(window, 0);
      assert.equal(await said(), 'Nothing has that name.');
      await window.press('Escape');

      await start('shop');
      await remove('store');
      await openBox(window);
      assert.deepEqual(await filesFor(window, 'only'), []);
      assert.match(await said(), /^The files can't be searched: ./);
      await window.press('Escape');
      await letStartsFail(window, 0);
      assert.deepEqual(window.problems, []);
    });
  });
});
