// End to end in the real window. Run with `build.cmd e2e`.

import assert from 'node:assert/strict';
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { test } from 'node:test';

import { withProject } from './project.mjs';
import { openWindow, tempHome } from './window.mjs';

const DIALOG = 'form.dialog-workspace';

test('a workspace made in the window opens a shell, and is there next time', async () => {
  const home = await tempHome();
  let window;
  try {
    window = await openWindow(home);

    await window.click('#new-workspace');
    await window.fill(`${DIALOG} input[id$="-name"]`, 'demo');
    await window.fill(`${DIALOG} input[id$="-dir"]`, home.projects);
    await window.click(`${DIALOG} button[type="submit"]`);
    await window.waitFor(
      'demo in the sidebar',
      () => document.querySelector('#workspace-list')?.textContent.includes('demo'),
    );
    assert.match(await home.config(), /\[workspaces\.demo\]/);
    assert.deepEqual(await window.tabs(), [], 'saving a workspace must not start anything');

    await window.click('#workspace-list li', 'demo');
    await window.click('.menu-item', 'Shell');
    await window.waitFor('the shell prompt', () => window.cliws.tabs()[0]?.screen.trim());
    const [tab] = await window.tabs();
    assert.equal(tab.running, true);
    assert.equal(tab.panes.length, 1);

    await window.type('echo typed-in-the-window');
    await window.press('Enter');
    // Once in the command line, once printed by the shell.
    await window.waitFor(
      'the output of echo',
      () => window.cliws.tabs()[0].screen.split('typed-in-the-window').length > 2,
    );
    await window.screenshot('workspace-shell');

    // A running session: closing asks first, and Cancel keeps everything.
    await window.click('#win-close');
    await window.click('.dialog-confirm .dialog-cancel');
    assert.equal((await window.tabs())[0].running, true);
    await window.click('#win-close');
    assert.equal(await window.closes(() => window.click('.dialog-confirm .dialog-actions button:not(.dialog-cancel)')), 0);

    window = await openWindow(home);
    await window.waitFor(
      'demo after opening the window again',
      () => document.querySelector('#workspace-list')?.textContent.includes('demo'),
    );
    assert.deepEqual(await window.tabs(), [], 'nothing starts by itself');
  } finally {
    await window?.stop();
    await home.remove();
  }
});

test('a workspace whose directory does not exist is refused, and the form stays open', async () => {
  const home = await tempHome();
  let window;
  try {
    window = await openWindow(home);
    await window.click('#new-workspace');
    await window.fill(`${DIALOG} input[id$="-name"]`, 'ghost');
    await window.fill(`${DIALOG} input[id$="-dir"]`, `${home.projects}-missing`);
    await window.click(`${DIALOG} button[type="submit"]`);
    const message = await window.waitFor('the reason', (dialog) => {
      const shown = [...document.querySelectorAll(`${dialog} .dialog-error, ${dialog} .field-hint`)];
      return shown.map((n) => n.textContent).find((text) => /not a folder|exist/i.test(text));
    }, DIALOG);
    assert.ok(message);
    assert.equal(await home.config(), '');
  } finally {
    await window?.stop();
    await home.remove();
  }
});

test('a recent folder is saved as a workspace, with a name made of its own', async () => {
  const home = await tempHome();
  let window;
  try {
    const dir = path.join(home.projects, 'My app (v2)');
    await mkdir(dir);
    await mkdir(path.dirname(home.stateFile), { recursive: true });
    await writeFile(home.stateFile, JSON.stringify({ dir_used: { [dir]: Math.floor(Date.now() / 1000) } }));
    window = await openWindow(home);

    await window.click('#recent-list .recent-item', 'My app (v2)', { button: 'right' });
    await window.click('.menu-item', 'Save as workspace…');
    const suggested = await window.waitFor('a name', (form) => document.querySelector(`${form} input[id$="-name"]`)?.value, DIALOG);
    assert.equal(suggested, 'My-app-v2');
    await window.click(`${DIALOG} button[type="submit"]`);
    await window.waitFor('the workspace in place of the recent folder', () => {
      const names = [...document.querySelectorAll('#workspace-list .ws-name')].map((name) => name.textContent);
      return names.join() === 'My-app-v2' && !document.querySelector('.recent-item');
    });
    assert.match(await home.config(), /\[workspaces\.My-app-v2\]/);
    assert.deepEqual(window.problems, []);
  } finally {
    await window?.stop();
    await home.remove();
  }
});

test('a workspace that gets another name keeps its open tab, also when it is removed', async () => {
  await withProject({ files: { 'a.txt': 'a\n', 'api/b.txt': 'b\n' }, also: { api: 'api' } }, async (window, { home }) => {
    const rows = () => window.look(() => [...document.querySelectorAll('#workspace-list > li')].map(({ dataset }) => dataset.name ?? 'a tab').join());
    await window.click('#workspace-list li', 'demo', { button: 'right' });
    await window.click('.menu-item', 'Edit…');
    await window.fill(`${DIALOG} input[id$="-name"]`, 'shop');
    await window.click(`${DIALOG} button[type="submit"]`);
    await window.waitFor('the new name, on the tab too', () => document.querySelector('.workspace-item[data-name="shop"] + .session-item') && window.cliws.tabs()[0].name.startsWith('shop: '));
    assert.match(await home.config(), /\[workspaces\.shop\]/);

    await window.click('#workspace-list li', 'shop', { button: 'right' });
    await window.click('.menu-item', 'Remove…');
    await window.click('.dialog-confirm button', 'Remove');
    await window.waitFor('it to go', () => !document.querySelector('.workspace-item[data-name="shop"]'));
    assert.equal(await rows(), 'api');
    assert.equal(await window.look(() => document.querySelector('#workspace-list [aria-selected="true"]')?.dataset.name), 'api', 'the one next to it is chosen');
    assert.equal((await window.tabs())[0].running, true);
    assert.deepEqual(window.problems, []);
  });
});

test('a terminal that is still starting leaves the keys where the user went', async () => {
  await withProject({ files: {}, repo: false }, async (window) => {
    const prompt = (pane) =>
      window.waitFor(`a prompt in pane ${pane}`, (pane) => /[>$#%]$/.test(window.cliws.tabs()[0].panes[pane]?.screen.trim() ?? ''), pane);
    const searched = () => window.look(() => [document.activeElement.id, document.querySelector('#ws-search').value]);
    await window.type('exit');
    await window.press('Enter');
    await window.click('.exit-bar button', 'Restart');
    await window.click('#ws-search'); // before the shell is there
    await prompt(0);
    await window.type('de');
    assert.deepEqual(await searched(), ['ws-search', 'de']);

    // The same for a pane that was empty.
    await window.press('l', { ctrl: true, shift: true });
    await window.click('.menu-item', '2 side by side');
    await window.click('.pane-choice', 'Shell');
    await window.click('#ws-search');
    await prompt(1);
    await window.type('mo');
    assert.deepEqual(await searched(), ['ws-search', 'demo']);
  });
});

test('a saved command starts when it is picked, and Enter runs it again', async () => {
  // Every run adds a line to the file, which tells one run from the next.
  const commands = { note: 'echo "ran in %CLIWS_WORKSPACE%" >> runs.txt && type runs.txt' };
  await withProject({ files: {}, repo: false, shell: false, commands }, async (window, project) => {
    const ran = (tab, pane, times) =>
      window.waitFor(
        `run ${times} to end in pane ${pane} of tab ${tab}`,
        (tab, pane, times) => {
          const shown = window.cliws.tabs()[tab]?.panes[pane];
          return shown?.exitCode === 0 && shown.screen.split('"ran in demo"').length === times + 1;
        },
        tab,
        pane,
        times,
      );
    assert.deepEqual(await window.tabs(), [], 'nothing starts by itself');

    await window.click('#workspace-list li', 'demo');
    await window.hover('.menu-item', 'note');
    await window.waitFor('the menu to be there', () => getComputedStyle(document.querySelector('.menu')).opacity === '1');
    await window.screenshot('saved-command-menu');
    await window.click('.menu-item', 'note');
    await ran(0, 0, 1);
    await window.screenshot('saved-command-ended');
    assert.match(await window.look(() => document.querySelector('.exit-bar').textContent), /exited with code 0/);
    await window.press('Enter');
    await ran(0, 0, 2);

    await window.press('l', { ctrl: true, shift: true });
    await window.click('.menu-item', '2 side by side');
    await window.hover('.pane-choice', 'note');
    await window.screenshot('saved-command-pane');
    const [name, line, button] = await window.look(() => {
      const choice = [...document.querySelectorAll('.pane-choice')].at(-1);
      const [, name, line] = choice.children;
      return [name.scrollWidth <= name.clientWidth, line.getBoundingClientRect().right, choice.getBoundingClientRect().right];
    });
    assert.ok(name && line <= button, 'a long command must leave room for its name');
    await window.click('.pane-choice', 'note');
    await ran(0, 1, 3);
    assert.equal((await window.tabs())[0].panes[1].launch, 'run:note');

    await window.click('#new-tab');
    await window.click('.menu-item', 'demo');
    await window.click('.menu-item', 'note');
    await ran(1, 0, 4);
    const runs = (await project.read('runs.txt')).trim().split(/\s*\r?\n/);
    assert.deepEqual(runs, Array(4).fill('"ran in demo"'), 'one run for every pick and Enter');
    // cmd's title is its own path, which says less than the name the command was given.
    assert.deepEqual((await window.tabs()).map((tab) => tab.name), ['demo: note', 'demo: note']);

    // A tab follows its workspace to another name, and so does the command.
    await window.click('#workspace-list li', 'demo', { button: 'right' });
    await window.click('.menu-item', 'Edit…');
    await window.fill(`${DIALOG} input[id$="-name"]`, 'site');
    await window.click(`${DIALOG} button[type="submit"]`);
    await window.waitFor('the new name on the tab', () => window.cliws.tabs()[1].name === 'site: note');
    await window.click('.terminal-pane');
    await window.press('Enter');
    await window.waitFor('the run in site', () => window.cliws.tabs()[1].screen.includes('"ran in site"'));

    const logs = path.join(project.dir, '..', 'cliws', 'data', 'logs');
    const log = (await Promise.all((await readdir(logs)).map((name) => readFile(path.join(logs, name), 'utf8')))).join('');
    assert.match(log, /run:note/);
    assert.doesNotMatch(log, /runs\.txt/, 'the log has the name of a command, not its text');
    assert.deepEqual(window.problems, []);
  });
});

test('a layout with a saved command is made in the window, and runs it only when it is opened', async () => {
  // Every run adds a line to the file, which tells one run from the next.
  const commands = { note: 'echo ran in %CLIWS_WORKSPACE%>> runs.txt && type runs.txt' };
  await withProject({ files: {}, repo: false, shell: false, commands }, async (first, project) => {
    let window = first;
    const runs = async () => (await project.read('runs.txt').catch(() => '')).split(/\s*\r?\n/).filter(Boolean);
    const ended = (tab) =>
      window.waitFor(`the command to end in tab ${tab}`, (tab) => window.cliws.tabs()[tab]?.panes[0].exitCode === 0, tab);
    const prompt = (tab) =>
      window.waitFor(
        `a prompt next to it in tab ${tab}`,
        (tab) => /[>$#%]$/.test(window.cliws.tabs()[tab]?.panes[1]?.screen.trim() ?? ''),
        tab,
      );
    const launches = async (tab) => (await window.tabs())[tab].panes.map((pane) => pane.launch);
    const edit = async (name) => {
      await window.click('#workspace-list li', name, { button: 'right' });
      await window.click('.menu-item', 'Edit…');
      await window.waitFor('the dialog', (dialog) => document.querySelector(dialog), DIALOG);
      return window.look((dialog) => {
        const selects = [...document.querySelectorAll(`${dialog} .layout-pane-select`)].filter((n) => n.getClientRects().length);
        return {
          runs: selects.map((select) => select.selectedOptions[0].textContent),
          commands: [...selects[1].querySelectorAll('optgroup[label="Commands"] option')].map((n) => n.textContent),
        };
      }, DIALOG);
    };
    const save = async () => {
      await window.click(`${DIALOG} button[type="submit"]`);
      await window.waitFor('the dialog to close', (dialog) => !document.querySelector(dialog), DIALOG);
    };
    try {
      await window.click('#workspace-list li', 'demo');
      await window.click('.menu-item', 'note');
      await ended(0);
      await window.press('l', { ctrl: true, shift: true });
      await window.click('.menu-item', '2 side by side');
      await window.click('.pane-choice', 'Shell');
      await prompt(0);
      await window.press('l', { ctrl: true, shift: true });
      await window.click('.menu-item', 'Save as the layout of demo');
      await window.waitFor('the message', () =>
        document.querySelector('#status-left').textContent.includes('Saved the layout of demo: run:note, shell'),
      );
      assert.match(await project.home.config(), /panes = \["run:note", "shell"\]/);

      // The form saves every pane again, so it has to know what they run.
      assert.deepEqual(await edit('demo'), { runs: ['note', 'Shell'], commands: ['note'] });
      await window.hover(`${DIALOG} .layout-pane-label`, 'Pane 2'); // scrolls the panes into view
      await window.screenshot('saved-command-layout-form');
      await window.fill(`${DIALOG} input[id$="-name"]`, 'site');
      await save();
      assert.match(await project.home.config(), /\[workspaces\.site\][^[]*panes = \["run:note", "shell"\]/);
      assert.deepEqual(await runs(), ['ran in demo'], 'saving a layout runs nothing');
      assert.deepEqual(window.problems, []);
      await window.stop();

      window = await openWindow(project.home);
      await window.click('#last-tabs button', 'Reopen 1 tab');
      await prompt(0);
      assert.deepEqual(await launches(0), [null, 'shell'], 'the tabs of last time start only shells');
      assert.equal(await window.look(() => document.querySelector('.pane-choice-label').textContent), 'note');
      assert.deepEqual(await runs(), ['ran in demo']);

      await window.click('#workspace-list li', 'site', { count: 2 });
      await ended(1);
      await prompt(1);
      assert.deepEqual(await launches(1), ['run:note', 'shell']);
      assert.deepEqual(await runs(), ['ran in demo', 'ran in site']);
      await window.screenshot('saved-command-layout');

      // Taken out of config.toml by hand: the pane still says what it's for, and saving the form keeps it.
      const config = path.join(project.home.root, 'cliws', 'config', 'config.toml');
      const text = await readFile(config, 'utf8');
      await writeFile(config, text.replace(/^note = .*\n/m, ''));
      await window.reload();
      assert.deepEqual(await edit('site'), { runs: ['(missing command note)', 'Shell'], commands: [] });
      await save();
      assert.match(await project.home.config(), /panes = \["run:note", "shell"\]/);
      assert.deepEqual(window.problems, []);
    } finally {
      await window.stop();
    }
  });
});
