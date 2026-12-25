// End to end in the real window. Run with `build.cmd e2e`.

import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';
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
    await window.click('.dialog-confirm .dialog-actions button:not(.dialog-cancel)');
    assert.equal(await window.exited, 0);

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
