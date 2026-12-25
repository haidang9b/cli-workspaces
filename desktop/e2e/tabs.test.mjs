// The tabs that were open come back, end to end. Run with `build.cmd e2e`.
// What comes back of a tab, and what doesn't, is tested in src/tabs.rs.

import assert from 'node:assert/strict';
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

import { openWindow, tempHome } from './window.mjs';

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

describe('The tabs of last time', { concurrency: 3 }, () => {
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
      const choices = await window.look(() =>
        [...document.querySelectorAll('.pane-choice-label')].filter((n) => n.getClientRects().length).map((n) => n.textContent),
      );
      assert.deepEqual(choices.slice(0, 2), ['Claude Code', 'Shell']);
      assert.equal(new Set(choices).size, choices.length, 'and only once');
      await window.screenshot('reopen-tabs-pane');
      await window.click('.pane-choice', 'Claude Code');
      await window.waitFor('the CLI', () => window.cliws.tabs()[1].panes[0].screen.includes('stub claude'));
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
        return { why: node.querySelector('.pane-picker-error').textContent, first: node.querySelector('.pane-choice-label').textContent };
      });
      assert.match(picker.why, /profile work/);
      await window.screenshot('reopen-tabs-gone');
      assert.equal(picker.first, 'Shell');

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
      await first.click(SAY_YES);
      assert.equal(await first.exited, 0);
      await remembers(['*demo [single] shell']);
    });
  });
});
