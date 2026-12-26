// The tabs and their panes, end to end: going through them, names, layouts, and that they come back. Run with
// `build.cmd e2e`. What comes back of a tab, and what doesn't, is tested in src/tabs.rs.

import assert from 'node:assert/strict';
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

import { WINDOWS, openWindow, tempHome } from './window.mjs';

const TITLE = 'Fix the login test'; // what the stub CLI says it's doing
const SAY_YES = '.dialog-confirm .dialog-actions button:not(.dialog-cancel)';

/** Workspaces `demo` (with `commands`: { name: line }), `api` and `docs`, each with a directory, and a stub `claude`. */
async function withHome(check, commands = {}) {
  const home = await tempHome();
  const windows = [];
  const names = ['demo', 'api', 'docs'];
  const dirs = Object.fromEntries(names.map((name) => [name, path.join(home.projects, name)]));
  try {
    for (const name of names) await mkdir(dirs[name]);
    await home.stub('claude', TITLE);
    const config = path.join(home.root, 'cliws', 'config');
    await mkdir(config, { recursive: true });
    const saved = names.map((name) => `[workspaces.${name}]\ndir = ${JSON.stringify(dirs[name])}\n`);
    const lines = Object.entries(commands).map(([name, line]) => `${name} = ${JSON.stringify(line)}\n`);
    if (lines.length) saved.push(`[workspaces.demo.commands]\n${lines.join('')}`);
    await writeFile(path.join(config, 'config.toml'), saved.join('\n'));
    const state = () => readFile(home.stateFile, 'utf8').catch(() => '');
    await check({
      dirs,
      async open(options) {
        const window = await openWindow(home, options);
        windows.push(window);
        return window;
      },
      config: home.config,
      state,
      async writeState(state) {
        await mkdir(path.dirname(home.stateFile), { recursive: true });
        await writeFile(home.stateFile, typeof state === 'string' ? state : JSON.stringify(state));
      },
      /** Wait until these are the tabs in state.json: each as `sketch` draws it. */
      async remembers(expected) {
        const now = async () => {
          try {
            return (JSON.parse((await state()) || '{}').tabs ?? []).map(sketch);
          } catch (err) {
            return err.message; // still the broken one
          }
        };
        for (let i = 0; i < 50 && JSON.stringify(await now()) !== JSON.stringify(expected); i++) await sleep(100);
        assert.deepEqual(await now(), expected);
      },
    });
  } finally {
    for (const window of windows) await window.stop();
    await home.remove();
  }
}

/** A tab of state.json in a few words: "*api review [columns] claude, shell=tests"; `*`: in front. */
function sketch({ front, workspace, name, layout, panes }) {
  const label = ({ launch }) => (launch ? [launch.tool ?? launch.kind, launch.profile].filter(Boolean).join(':') : 'empty');
  const ran = panes.map((pane) => label(pane) + (pane.name ? `=${pane.name}` : ''));
  return `${front ? '*' : ''}${[workspace, name].filter(Boolean).join(' ')} [${layout}] ${ran.join(', ')}`;
}

/** Open `what` in a workspace, from its menu. */
async function start(window, workspace, what) {
  await window.click('#workspace-list li', workspace);
  await window.click('.menu-item', what);
}

const prompt = (window, tab, pane = 0) =>
  window.waitFor(
    `a prompt in pane ${pane} of tab ${tab}`,
    (tab, pane) => /[>$#%]$/.test(window.cliws.tabs()[tab]?.panes[pane]?.screen.trim() ?? ''),
    tab,
    pane,
  );

/** The offer on the start screen: { reopen: its button, tabs: what it lists }, or null when there is none. */
const offer = (window) =>
  window.look(() => {
    const node = document.querySelector('#last-tabs');
    if (!node?.getClientRects().length) return null;
    const tabs = [...node.querySelectorAll('.last-tab')].map((row) => [...row.querySelectorAll('.last-tab-name, .last-tab-dir')].map((n) => n.textContent));
    return { reopen: node.querySelector('button.primary').textContent, tabs };
  });
const offered = (window, count) =>
  window.waitFor(
    `an offer to reopen ${count}`,
    (count) => {
      const button = document.querySelector('#last-tabs button.primary');
      return button?.getClientRects().length && !button.disabled && button.textContent === `Reopen ${count} ${count === 1 ? 'tab' : 'tabs'}`;
    },
    count,
  );

const says = (window, ...parts) =>
  window.waitFor(
    `the message ${parts.join(' ')}`,
    (parts) => {
      const text = document.querySelector('#status-left').textContent;
      return parts.every((part) => text.includes(part));
    },
    parts,
  );

/** Close the tab in front, which has something running. */
async function closeTab(window) {
  await window.press('w', { ctrl: true, shift: true });
  await window.click(SAY_YES);
  await window.waitFor('the question to go away', () => !document.querySelector('.dialog-confirm'));
}

/** The tab in front: its place in the tab bar, from 0. */
const inFront = (window) => window.look(() => window.cliws.tabs().findIndex((tab) => tab.active));

/** Give the tab in front the layout `name`, with the button. */
async function layout(window, name) {
  await window.click('#tab-layout');
  await window.click('.menu-item', name);
}

/** How wide each pane on show is, in percent of them all. */
const widths = (window) =>
  window.look(() => {
    const panes = [...document.querySelectorAll('.tab-view:not([hidden]) .split-pane')].map((pane) => pane.getBoundingClientRect().width);
    return panes.map((width) => Math.round((100 * width) / panes.reduce((sum, one) => sum + one, 0)));
  });

describe('The tabs', { concurrency: WINDOWS }, () => {
  test('are gone through with the keys, and close with the mouse', async () => {
    await withHome(async ({ open, dirs }) => {
      const window = await open();
      for (const [i, name] of Object.keys(dirs).entries()) {
        await start(window, name, 'Shell');
        await prompt(window, i);
      }
      const went = [];
      for (const [key, held] of [
        ['Tab', { ctrl: true }],
        ['Tab', { ctrl: true, shift: true }],
        ['1', { ctrl: true }],
        ['3', { ctrl: true }],
        ['PageUp', { ctrl: true }],
        ['PageDown', { ctrl: true }],
        ['2', { ctrl: true }],
        ['9', { ctrl: true }],
      ]) {
        await window.press(key, held);
        went.push(await inFront(window));
      }
      assert.deepEqual(went, [0, 2, 0, 2, 1, 2, 1, 1], 'around at both ends, and no ninth tab');
      assert.equal(await window.look(() => document.querySelector('#titlebar-title').textContent), `api — ${dirs.api}`);

      // The text size is that of every tab, and doesn't end or change anything in them.
      const rows = async () => (await window.tabs())[1].panes[0].size.rows;
      const usual = await rows();
      for (let i = 0; i < 4; i += 1) await window.press('=', { ctrl: true });
      await window.waitFor('fewer lines', (usual) => window.cliws.tabs()[1].panes[0].size.rows < usual, usual);
      await window.press('0', { ctrl: true });
      await window.waitFor('as many as before', (usual) => window.cliws.tabs()[1].panes[0].size.rows === usual, usual);

      await window.hover('.tab', 'demo');
      await window.click('.tab:first-child .tab-close');
      await window.click(SAY_YES);
      await window.waitFor('two tabs', () => window.cliws.tabs().length === 2);
      assert.equal(await inFront(window), 0, 'api is still in front');
      await window.click('.tab', 'docs', { button: 'middle' });
      await window.click('.dialog-confirm .dialog-cancel');
      assert.equal((await window.tabs()).length, 2);
      await window.click('.tab', 'docs', { button: 'middle' });
      await window.click(SAY_YES);
      await window.waitFor('one tab', () => window.cliws.tabs().length === 1);
      await closeTab(window);
      await window.waitFor('the start screen, and the keyboard in the sidebar', () => document.querySelector('#welcome').getClientRects().length && document.activeElement.id === 'workspace-list');
      assert.deepEqual(window.problems, []);
    });
  });

  test('that have no room are reached with the mouse wheel', async () => {
    await withHome(async ({ dirs, open, writeState }) => {
      // They wait for a choice, so nothing runs in them.
      const panes = [{ launch: { kind: 'tool', tool: 'claude' } }];
      const names = Array.from({ length: 16 }, (_, i) => `a tab with a name ${i + 1}`);
      const tabs = names.map((name, i) => ({ dir: dirs.demo, workspace: 'demo', name, layout: 'single', panes, front: i === 0 }));
      await writeState({ workspace_used: {}, tabs });
      const window = await open();
      await offered(window, 16);
      await window.click('#last-tabs button', 'Reopen 16 tabs');
      await window.waitFor('the tabs', () => window.cliws.tabs().length === 16);
      await window.inRow('#tabs', '.tab:first-child');
      for (let i = 0; i < 30; i += 1) await window.wheel('#tabs', 100);
      await window.inRow('#tabs', '.tab:last-child');
      await window.screenshot('tabs-wheel');
      assert.equal(await inFront(window), 0, 'only the tab bar moved');
      await window.click('.tab:last-child');
      assert.equal(await inFront(window), 15);
      for (let i = 0; i < 30; i += 1) await window.wheel('#tabs', -100);
      await window.inRow('#tabs', '.tab:first-child');
      assert.deepEqual(window.problems, []);
    });
  });

  test('keep the name the user gives them, until that is taken away', async () => {
    await withHome(async ({ open }) => {
      const window = await open();
      await start(window, 'demo', 'Claude Code');
      await window.waitFor('the title the CLI set', (title) => window.cliws.tabs()[0]?.name === `demo: ${title}`, TITLE);
      const name = async () => (await window.tabs())[0].name;

      await window.click('.tab', 'demo', { count: 2 });
      await window.type('nothing');
      await window.press('Escape');
      await window.waitFor('no text box', () => !document.querySelector('.rename-input'));
      assert.equal(await name(), `demo: ${TITLE}`);

      await window.press('r', { ctrl: true, shift: true });
      await window.type('  login   work ');
      await window.click('.terminal-pane'); // somewhere else: that keeps it too
      await window.waitFor('the name', () => window.cliws.tabs()[0].name === 'login work');
      assert.match(await window.look(() => document.querySelector('.tab').dataset.tip), new RegExp(TITLE), 'its tooltip still has what the program says');

      await window.click('.tab', 'login work', { button: 'right' });
      await window.click('.menu-item', 'Use the automatic name');
      await window.waitFor('the automatic name', (title) => window.cliws.tabs()[0].name === `demo: ${title}`, TITLE);
      assert.equal((await window.tabs())[0].running, true);
      assert.deepEqual(window.problems, []);
    });
  });
});

describe('The panes of a tab', { concurrency: WINDOWS }, () => {
  test('are made wider with the mouse and even again, and gone through with Alt and an arrow', async () => {
    await withHome(async ({ open }) => {
      const window = await open();
      await start(window, 'demo', 'Shell');
      await prompt(window, 0);
      await layout(window, '2 side by side');
      // The keys of an empty pane: down and up again, then the first entry by its number.
      await window.waitFor('the empty pane', () => document.activeElement.closest('.pane-picker'));
      await window.press('ArrowDown');
      await window.press('ArrowDown');
      await window.press('ArrowUp');
      assert.equal(await window.look(() => document.activeElement.querySelector('.pane-choice-label')?.textContent), 'Shell');
      await window.press('1');
      await prompt(window, 0, 1);
      assert.deepEqual(await widths(window), [50, 50]);

      const cols = async () => (await window.tabs())[0].panes.map((pane) => pane.size.cols);
      const before = await cols();
      await window.pull(['.pane-divider'], ['.split-pane']);
      assert.deepEqual(await widths(window), [25, 75]);
      await window.pull(['.pane-divider'], ['#ws-search']);
      assert.deepEqual(await widths(window), [15, 85], 'a pane never goes away');
      await window.waitFor('the terminals to follow', ([left, right]) => {
        const [one, two] = window.cliws.tabs()[0].panes.map((pane) => pane.size.cols);
        return one < left && two > right;
      }, before);
      await window.screenshot('panes-dragged');
      await layout(window, 'Even sizes');
      assert.deepEqual(await widths(window), [50, 50]);

      const focused = async () => (await window.tabs())[0].focus;
      const first = await focused();
      await window.press('ArrowLeft', { alt: true });
      const left = await focused();
      await window.press('ArrowLeft', { alt: true });
      const still = await focused();
      await window.press('ArrowRight', { alt: true });
      assert.deepEqual([first, left, still, await focused()], [1, 0, 0, 1]);
      await window.type('echo in-the-right-one');
      await window.waitFor('the keys in the pane on the right', () => window.cliws.tabs()[0].panes[1].screen.includes('in-the-right-one'));
      assert.deepEqual(window.problems, []);
    });
  });

  test('go when there is no room for them: the empty ones first, one that runs only after a question', async () => {
    await withHome(async ({ open }) => {
      const window = await open();
      await start(window, 'demo', 'Shell');
      await prompt(window, 0);
      await layout(window, '4: 2 × 2');
      await window.waitFor('four panes', () => window.cliws.tabs()[0].panes.length === 4);
      await window.click('.split-pane:nth-of-type(3) .pane-choice', 'Shell');
      await prompt(window, 0, 2);
      const panes = async () => (await window.tabs())[0].panes.map((pane) => pane.running);
      assert.deepEqual(await panes(), [true, false, true, false]);

      await layout(window, '2 stacked');
      await window.waitFor('two panes', () => window.cliws.tabs()[0].panes.length === 2);
      assert.deepEqual(await panes(), [true, true]);

      await layout(window, '1 pane');
      await window.waitFor('the question', () => /has room for 1 pane, so this ends a running session/.test(document.querySelector('.dialog-confirm')?.textContent ?? ''));
      await window.click('.dialog-confirm .dialog-cancel');
      assert.deepEqual(await panes(), [true, true]);
      await layout(window, '1 pane');
      await window.click('.dialog-confirm button', 'End and change');
      await window.waitFor('one pane', () => window.cliws.tabs()[0].panes.length === 1);
      assert.deepEqual(await panes(), [true]);
      assert.deepEqual(window.problems, []);
    });
  });
});

describe('The tabs of last time', { concurrency: WINDOWS }, () => {
  test('come back on a click with their layouts and names, and a CLI waits for a choice', async () => {
    await withHome(async ({ dirs, open, remembers, state }) => {
      let window = await open();
      assert.equal(await offer(window), null, 'nothing was open before');

      // A shell with a name of its own.
      await start(window, 'demo', 'Shell');
      await prompt(window, 0);
      await window.press('r', { ctrl: true, shift: true });
      await window.type('dev server');
      await window.press('Enter');
      // A CLI, and a shell next to it in a pane with a name.
      await start(window, 'api', 'Claude Code');
      await window.waitFor('the title the CLI set', (title) => window.cliws.tabs()[1]?.panes[0].title.includes(title), TITLE);
      await window.press('l', { ctrl: true, shift: true });
      await window.click('.menu-item', '2 side by side');
      await window.click('.pane-choice', 'Shell');
      await prompt(window, 1, 1);
      await window.click('.pane-header', 'Shell', { count: 2 });
      await window.type('tests');
      await window.press('Enter');
      await window.click('.tab', 'dev server');
      const before = ['*demo dev server [single] shell', 'api [columns] claude, shell=tests'];
      await remembers(before);
      assert.doesNotMatch(await state(), /login/, 'what a program says is not saved');

      await window.stop(); // killed, with everything running

      window = await open();
      await offered(window, 2);
      assert.deepEqual(await window.tabs(), [], 'nothing opens by itself');
      assert.deepEqual((await offer(window)).tabs, [
        ['dev server', dirs.demo],
        ['api: claude + shell', dirs.api],
      ]);
      await window.screenshot('reopen-tabs-offer');

      // Something else first: the offer is still there afterwards.
      await start(window, 'docs', 'Shell');
      await prompt(window, 0);
      await remembers(['*docs [single] shell']);
      assert.equal(await offer(window), null);
      await closeTab(window);
      await offered(window, 2);
      await remembers(before);

      await window.click('#last-tabs button', 'Reopen 2 tabs');
      await prompt(window, 0);
      await prompt(window, 1, 1);
      const [first, second] = await window.tabs();
      assert.deepEqual([first.name, first.dir, first.active, first.running], ['dev server', dirs.demo, true, true]);
      assert.deepEqual([second.layout, second.dir, second.active], ['columns', dirs.api, false]);
      assert.deepEqual(
        second.panes.map(({ launch, name, running }) => [launch, name, running]),
        [[null, '', false], ['shell', 'tests', true]],
        'a CLI is not started again by itself',
      );
      await window.type('echo typed-in-front');
      await window.waitFor('the keys in the tab in front', () => window.cliws.tabs()[0].screen.includes('typed-in-front'));
      await sleep(2000);
      assert.equal((await window.tabs())[1].activity, 'seen', "a shell's first prompt is no news");
      await remembers(before); // the CLI too, although nobody has chosen yet

      await window.click('.tab', 'api');
      const listed = () =>
        window.look(() =>
          [...document.querySelectorAll('.pane-choice-label')].filter((n) => n.getClientRects().length).map((n) => n.textContent),
        );
      const choices = await listed();
      assert.deepEqual(choices.slice(0, 3), ['Resume…', 'Claude Code', 'Shell']);
      assert.equal(new Set(choices).size, choices.length, 'and only once');
      await window.screenshot('reopen-tabs-pane');
      await window.click('.pane-choice-label', 'Claude Code');
      await window.waitFor('the CLI', () => window.cliws.tabs()[1].panes[0].screen.includes('stub claude'));

      // Closed by hand, it's an empty pane like any other.
      await window.click('.split-pane.focused .pane-close');
      await window.click(SAY_YES);
      await window.waitFor('the pane to be empty', () => !window.cliws.tabs()[1].panes[0].launch);
      const usual = await listed();
      assert.deepEqual([usual[0], usual.at(-1)], ['Shell', 'Resume…']);
      assert.deepEqual(window.problems, []);
    });
  });

  test('come back without what is gone, which is said, and can be forgotten', async () => {
    await withHome(async ({ dirs, open, remembers, state, writeState }) => {
      const shell = { launch: { kind: 'shell' } };
      await writeState({
        workspace_used: {},
        tabs: [
          { dir: dirs.docs, workspace: 'docs', layout: 'single', panes: [shell], front: true },
          { dir: dirs.demo, workspace: 'demo', layout: 'single', panes: [shell] },
          { dir: dirs.api, workspace: 'api', layout: 'rows', panes: [{ launch: { kind: 'tool', tool: 'claude', profile: 'work' } }, shell] },
        ],
      });
      await rm(dirs.docs, { recursive: true });
      let window = await open();
      await offered(window, 3);
      await window.click('#last-tabs button', 'Reopen 3 tabs');
      await window.click('#ws-search'); // before the shells are there
      await says(window, dirs.docs, 'The profile work is gone: choose what to run in api.');
      await prompt(window, 0);
      await window.type('ap');
      assert.equal(await window.look(() => document.querySelector('#ws-search').value), 'ap', 'the keys stay where the user went');
      await window.click('#ws-search-clear');
      const tabs = await window.tabs();
      assert.deepEqual(tabs.map((tab) => tab.dir), [dirs.demo, dirs.api]);
      await window.click('.tab', 'api');
      await prompt(window, 1, 1);
      const picker = await window.look(() => {
        const node = [...document.querySelectorAll('.pane-picker')].find((n) => n.getClientRects().length);
        const first = [...node.querySelectorAll('.pane-choice-label')].slice(0, 2).map((n) => n.textContent);
        return { why: node.querySelector('.pane-picker-error').textContent, first };
      });
      assert.match(picker.why, /profile work/);
      await window.screenshot('reopen-tabs-gone');
      assert.deepEqual(picker.first, ['Resume…', 'Shell'], 'no other account of that CLI is suggested');

      // Its directory may be back later, so that one is still offered, until it's forgotten.
      await closeTab(window);
      await closeTab(window);
      await offered(window, 1);
      await remembers(['*docs [single] shell']);
      await window.click('#last-tabs button', 'Forget');
      await window.waitFor('no offer', () => !document.querySelector('#last-tabs').getClientRects().length);
      await remembers([]);
      assert.deepEqual(window.problems, []);
      await window.stop();

      await writeState('{ "tabs": [');
      window = await open();
      assert.equal(await offer(window), null, "a state.json that can't be read is an empty start");
      assert.deepEqual(await window.tabs(), []);
      await start(window, 'demo', 'Shell');
      await remembers(['*demo [single] shell']);
      assert.deepEqual(window.problems, []);
      assert.match(await state(), /workspace_used/);
    });
  });

  test('come back with a saved command waiting on top, which runs when it is picked', async () => {
    const line = 'echo ran>> runs.txt';
    await withHome(async ({ dirs, open, writeState }) => {
      const launch = { kind: 'command', name: 'note' };
      await writeState({ workspace_used: {}, tabs: [{ dir: dirs.demo, workspace: 'demo', layout: 'single', panes: [{ launch }], front: true }] });
      const window = await open();
      await offered(window, 1);
      await window.click('#last-tabs button', 'Reopen 1 tab');
      await window.waitFor('the list', () => document.querySelector('.pane-picker')?.getClientRects().length);
      const first = await window.look(() => document.querySelector('.pane-choice-label').textContent);
      assert.equal(first, 'note');
      const runs = () => readFile(path.join(dirs.demo, 'runs.txt'), 'utf8').catch(() => '');
      await sleep(500);
      assert.equal(await runs(), '', 'it waits to be picked');
      await window.click('.pane-choice', 'note');
      for (let i = 0; i < 50 && !(await runs()); i++) await sleep(100);
      assert.match(await runs(), /^ran/);
      assert.deepEqual(window.problems, []);
    }, { note: line });
  });

  test('a pane that waits is saved in a layout as what is on top of its list', async () => {
    await withHome(async ({ dirs, open, writeState, config }) => {
      const claude = { launch: { kind: 'tool', tool: 'claude' } };
      const command = (name) => ({ launch: { kind: 'command', name } });
      await writeState({
        workspace_used: {},
        tabs: [
          { dir: dirs.demo, workspace: 'demo', layout: 'columns', panes: [claude, command('note')], front: true },
          // A command that was removed since, so nothing waits there.
          { dir: dirs.api, workspace: 'api', layout: 'columns', panes: [command('gone'), claude] },
        ],
      });
      const window = await open();
      await offered(window, 2);
      await window.click('#last-tabs button', 'Reopen 2 tabs');
      const save = async (name, runs) => {
        await window.click('.tab', name);
        await window.press('l', { ctrl: true, shift: true });
        await window.click('.menu-item', `Save as the layout of ${name}`);
        await says(window, `Saved the layout of ${name}: ${runs}.`);
      };
      await save('demo', 'claude, run:note');
      assert.match(await config(), /\[workspaces\.demo\][^[]*panes = \["claude", "run:note"\]/);
      await save('api', 'shell, claude');
      assert.match(await config(), /\[workspaces\.api\][^[]*panes = \["shell", "claude"\]/);
      const running = (await window.tabs()).flatMap((tab) => tab.panes.map((pane) => pane.launch));
      assert.deepEqual(running, [null, null, null, null], 'saving starts nothing');
      assert.deepEqual(window.problems, []);
    }, { note: 'echo ran>> runs.txt' });
  });

  test('are those of the window that was quit last, when there were two', async () => {
    await withHome(async ({ open, remembers }) => {
      const first = await open();
      await start(first, 'demo', 'Shell');
      await prompt(first, 0);
      const second = await open({ browser: 'webview-2' });
      await start(second, 'docs', 'Shell');
      await prompt(second, 0);
      await remembers(['*docs [single] shell']);
      await second.stop();
      await first.click('#win-close');
      assert.equal(await first.closes(() => first.click(SAY_YES)), 0);
      await remembers(['*demo [single] shell']);
    });
  });
});

/** Press the key that brings back the tab closed last. */
const bringBack = (window) => window.press('z', { ctrl: true, shift: true });

/** The names of the tabs, in order; `*`: in front. Only for tabs the user named. */
const named = async (window) => (await window.tabs()).map((tab) => (tab.active ? '*' : '') + tab.customName);

/** Wait until these are the tabs. */
const shows = (window, ...expected) =>
  window.waitFor(
    `the tabs ${expected.join(' ')}`,
    (expected) => window.cliws.tabs().map((tab) => (tab.active ? '*' : '') + tab.customName).join(' ') === expected,
    expected.join(' '),
  );

/** For state.json: a tab in `workspace` that nothing runs in, so that closing it asks nothing. */
const empty = (dirs, workspace, name) => ({ dir: dirs[workspace], workspace, name, layout: 'single', panes: [{}] });

/** A window with empty tabs: `tabs` as { name: workspace }. The first one is in front. */
async function openEmpty({ dirs, open, writeState }, tabs) {
  const all = Object.entries(tabs).map(([name, workspace]) => empty(dirs, workspace, name));
  await writeState({ workspace_used: {}, tabs: all });
  const window = await open();
  await offered(window, all.length);
  await window.click('#last-tabs button', 'Reopen');
  await window.waitFor('the tabs', (count) => window.cliws.tabs().length === count, all.length);
  return window;
}

const closeByMouse = async (window, name) => {
  await window.click('.tab', name, { button: 'middle' });
  await window.waitFor(`${name} to close`, (name) => !window.cliws.tabs().some((tab) => tab.customName === name), name);
};

describe('A closed tab', { concurrency: WINDOWS }, () => {
  test('comes back in its place with its layout and names, by key or from the menu', async () => {
    await withHome(async ({ open, remembers, state }) => {
      const window = await open();
      await start(window, 'demo', 'Shell');
      await prompt(window, 0);
      // A CLI, a shell next to it in a pane with a name, and a name for the tab.
      await start(window, 'api', 'Claude Code');
      await window.waitFor('the title the CLI set', (title) => window.cliws.tabs()[1]?.panes[0].title.includes(title), TITLE);
      await window.press('l', { ctrl: true, shift: true });
      await window.click('.menu-item', '2 side by side');
      await window.click('.pane-choice', 'Shell');
      await prompt(window, 1, 1);
      await window.click('.pane-header', 'Shell', { count: 2 });
      await window.type('tests');
      await window.press('Enter');
      await window.press('r', { ctrl: true, shift: true });
      await window.type('review');
      await window.press('Enter');
      await start(window, 'docs', 'Shell');
      await prompt(window, 2);
      await window.click('.tab', 'review');
      const before = ['demo [single] shell', '*api review [columns] claude, shell=tests', 'docs [single] shell'];
      await remembers(before);

      await closeTab(window);
      await remembers(['demo [single] shell', '*docs [single] shell']);
      const screen = (await window.tabs())[1].screen;
      await bringBack(window);
      await remembers(before);
      await prompt(window, 1, 1);
      const [, back, docs] = await window.tabs();
      assert.equal(back.name, 'review');
      assert.deepEqual(
        back.panes.map(({ launch, name, running }) => [launch, name, running]),
        [[null, '', false], ['shell', 'tests', true]],
        'a CLI is not started again by itself',
      );
      const choices = await window.look(() =>
        [...document.querySelectorAll('.pane-choice-label')].filter((n) => n.getClientRects().length).map((n) => n.textContent),
      );
      assert.deepEqual(choices.slice(0, 2), ['Resume…', 'Claude Code']);
      assert.equal(docs.screen, screen, 'the key is not for the program');
      await window.screenshot('reopen-closed-tab');
      assert.doesNotMatch(await state(), /login/, 'what a program says is not saved');

      // Its program ended, and the tab was closed with the button that is there then.
      await window.click('.tab', 'docs');
      await window.type('exit');
      await window.press('Enter');
      await window.click('.exit-bar button', 'Close tab');
      await remembers(['demo [single] shell', '*api review [columns] claude, shell=tests']);
      await window.click('.tab', 'demo', { button: 'right' });
      await window.waitFor('the menu to stand still', () => {
        const menu = document.querySelector('.menu');
        return menu && !menu.getAnimations({ subtree: true }).length;
      });
      await window.screenshot('reopen-closed-tab-menu');
      await window.click('.menu-item', 'Reopen closed tab');
      await prompt(window, 2);
      await remembers(['demo [single] shell', 'api review [columns] claude, shell=tests', '*docs [single] shell']);
      await window.type('echo typed-in-front');
      await window.waitFor('the keys in the tab that came back', () => window.cliws.tabs()[2].screen.includes('typed-in-front'));

      await bringBack(window);
      await says(window, 'No closed tab to bring back.');
      assert.equal((await window.tabs()).length, 3);
      assert.deepEqual(window.problems, []);
    });
  });

  test('is the last one closed, then the ones before it, up to ten', async () => {
    await withHome(async (home) => {
      const names = ['Alfa', 'Bravo', 'Charlie', 'Delta', 'Echo', 'Foxtrot', 'Golf', 'Hotel', 'India', 'Juliett', 'Kilo', 'Lima'];
      const window = await openEmpty(home, Object.fromEntries(names.map((name) => [name, 'demo'])));
      for (const name of ['Delta', 'Alfa', 'Lima', 'Echo', 'Charlie', 'Kilo', 'Bravo', 'Golf', 'Foxtrot']) await closeByMouse(window, name);
      // One that is opened meanwhile, and closed before some that were there longer.
      await start(window, 'docs', 'Shell');
      await prompt(window, 3);
      await window.press('r', { ctrl: true, shift: true });
      await window.type('new');
      await window.press('Enter');
      await shows(window, 'Hotel', 'India', 'Juliett', '*new');
      await closeByMouse(window, 'India');
      await closeByMouse(window, 'Hotel');
      await shows(window, 'Juliett', '*new');

      await bringBack(window);
      await shows(window, '*Hotel', 'Juliett', 'new');
      await bringBack(window);
      await shows(window, 'Hotel', '*India', 'Juliett', 'new');
      // Faster than they open.
      for (let i = 0; i < 8; i++) await bringBack(window);
      await shows(window, '*Alfa', 'Bravo', 'Charlie', 'Echo', 'Foxtrot', 'Golf', 'Hotel', 'India', 'Juliett', 'Kilo', 'Lima', 'new');
      await window.screenshot('reopen-closed-tabs-ten');
      await bringBack(window); // Delta was the eleventh
      await says(window, 'No closed tab to bring back.');
      assert.equal((await named(window)).length, 12);
      assert.deepEqual(window.problems, []);
    });
  });

  test('whose directory is gone is said and is not in the way of the others', async () => {
    await withHome(async (home) => {
      const { dirs, remembers } = home;
      const window = await openEmpty(home, { Alfa: 'demo', Bravo: 'docs', Charlie: 'demo', Delta: 'api' });
      await closeByMouse(window, 'Bravo');
      await closeByMouse(window, 'Delta');
      // Meanwhile a directory is deleted, and a workspace removed.
      await rm(dirs.api, { recursive: true });
      await window.click('#workspace-list li', 'docs', { button: 'right' });
      await window.click('.menu-item', 'Remove');
      await window.click(SAY_YES);
      await says(window, 'Removed workspace docs');

      await bringBack(window);
      await says(window, "A tab wasn't reopened", dirs.api);
      assert.deepEqual(await named(window), ['*Alfa', 'Charlie']);
      await window.screenshot('reopen-closed-tab-gone');
      await bringBack(window);
      await shows(window, 'Alfa', '*Bravo', 'Charlie');
      await remembers(['demo Alfa [single] empty', '*Bravo [single] empty', 'demo Charlie [single] empty']);
      // As with a drive that is connected again.
      await mkdir(dirs.api);
      await bringBack(window);
      await shows(window, 'Alfa', 'Bravo', 'Charlie', '*Delta');
      await remembers(['demo Alfa [single] empty', 'Bravo [single] empty', 'demo Charlie [single] empty', '*api Delta [single] empty']);
      assert.deepEqual(window.problems, []);
    });
  });

  test('stays closed when the key is for the text that is being typed', async () => {
    await withHome(async (home) => {
      const window = await openEmpty(home, { Alfa: 'demo', Bravo: 'demo' });
      await closeByMouse(window, 'Bravo');
      await window.press('r', { ctrl: true, shift: true });
      await window.type('Zulu');
      await window.press('z', { ctrl: true });
      const typed = () => window.look(() => document.querySelector('.rename-input')?.value);
      const undone = await typed();
      assert.notEqual(undone, 'Zulu');
      await bringBack(window);
      assert.equal(await typed(), 'Zulu', 'redo');
      await window.press('Enter');
      await shows(window, '*Zulu');
      await bringBack(window);
      await shows(window, 'Zulu', '*Bravo');
      assert.deepEqual(window.problems, []);
    });
  });
});
